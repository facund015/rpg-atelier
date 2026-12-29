use atelier_net::updater::{
    sha256_file_hex, sign_manifest_bytes, verify_manifest_bytes, verifying_key_b64_from_seed,
    PlatformAsset, UpdateManifest, UpdateTarget, DEFAULT_RELEASE_REPO,
    UPDATE_MANIFEST_SCHEMA_VERSION,
};
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;
use chrono::Utc;
use rand::rngs::OsRng;
use rand::RngCore;
use semver::Version;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

fn next_flag(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("missing value after {flag}"))
}

fn cmd_keygen(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let mut private_out: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--private-out" => private_out = Some(PathBuf::from(next_flag(&mut args, "--private-out")?)),
            other => return Err(format!("unknown argument for keygen: {other}")),
        }
    }
    let Some(out_path) = private_out else {
        return Err(String::from("usage: sign_release keygen --private-out <path>"));
    };

    let mut seed = [0u8; 32];
    OsRng.fill_bytes(&mut seed);
    let seed_b64 = BASE64_STANDARD.encode(seed);
    let pub_b64 = verifying_key_b64_from_seed(&seed);

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create '{}': {e}", parent.display()))?;
        }
    }
    fs::write(&out_path, format!("{seed_b64}\n"))
        .map_err(|e| format!("failed to write '{}': {e}", out_path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o600);
        fs::set_permissions(&out_path, perms)
            .map_err(|e| format!("failed to chmod 0600 '{}': {e}", out_path.display()))?;
    }

    println!("Public key (embed as RELEASE_PUBLIC_KEY_B64):");
    println!("{pub_b64}");
    println!(
        "Private seed written to {} (store its contents in GitHub Actions secret RELEASE_SIGNING_KEY and keep an offline backup; never commit it).",
        out_path.display()
    );
    Ok(())
}

fn cmd_manifest(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let mut bundle_dir: Option<PathBuf> = None;
    let mut version: Option<String> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut repo = String::from(DEFAULT_RELEASE_REPO);
    let mut tag_override: Option<String> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bundle-dir" => bundle_dir = Some(PathBuf::from(next_flag(&mut args, "--bundle-dir")?)),
            "--version" => version = Some(next_flag(&mut args, "--version")?),
            "--out-dir" => out_dir = Some(PathBuf::from(next_flag(&mut args, "--out-dir")?)),
            "--repo" => repo = next_flag(&mut args, "--repo")?,
            "--tag" => tag_override = Some(next_flag(&mut args, "--tag")?),
            other => return Err(format!("unknown argument for manifest: {other}")),
        }
    }

    let bundle_dir = bundle_dir.ok_or("missing --bundle-dir")?;
    let version = version.ok_or("missing --version")?;
    let out_dir = out_dir.ok_or("missing --out-dir")?;
    Version::parse(&version).map_err(|e| format!("invalid semver version '{version}': {e}"))?;
    let tag = tag_override.unwrap_or_else(|| format!("v{version}"));
    if tag != format!("v{version}") {
        return Err(format!("tag '{tag}' must equal 'v{version}'"));
    }

    let seed_b64 = std::env::var("RELEASE_SIGNING_KEY")
        .map_err(|_| String::from("RELEASE_SIGNING_KEY environment variable is not set"))?;
    let seed_bytes = BASE64_STANDARD
        .decode(seed_b64.trim())
        .map_err(|e| format!("RELEASE_SIGNING_KEY base64 decode failed: {e}"))?;
    let seed_arr: [u8; 32] = seed_bytes
        .try_into()
        .map_err(|_| String::from("RELEASE_SIGNING_KEY must decode to 32 bytes"))?;
    let pub_b64 = verifying_key_b64_from_seed(&seed_arr);

    let mut platforms = BTreeMap::new();
    for target in UpdateTarget::all() {
        let filename = target.expected_filename(&version);
        let asset_path = bundle_dir.join(&filename);
        if !asset_path.is_file() {
            return Err(format!(
                "missing expected release artifact: {}",
                asset_path.display()
            ));
        }
        let (sha256, size) = sha256_file_hex(&asset_path)
            .map_err(|e| format!("failed to hash '{}': {e}", asset_path.display()))?;
        let url = format!("https://github.com/{repo}/releases/download/{tag}/{filename}");
        platforms.insert(target.as_key().to_string(), PlatformAsset { url, sha256, size });
    }

    let manifest = UpdateManifest {
        schema_version: UPDATE_MANIFEST_SCHEMA_VERSION,
        version: version.clone(),
        tag: tag.clone(),
        published_at: Utc::now().to_rfc3339(),
        release_url: format!("https://github.com/{repo}/releases/tag/{tag}"),
        platforms,
    };
    let raw_manifest = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| format!("failed to serialize latest.json: {e}"))?;
    let sig_b64 = sign_manifest_bytes(&raw_manifest, &seed_b64)
        .map_err(|e| format!("failed to sign latest.json: {e}"))?;
    verify_manifest_bytes(&raw_manifest, &sig_b64, &pub_b64)
        .map_err(|e| format!("self-verification of latest.json failed: {e}"))?;

    fs::create_dir_all(&out_dir)
        .map_err(|e| format!("failed to create '{}': {e}", out_dir.display()))?;
    let manifest_path = out_dir.join("latest.json");
    let sig_path = out_dir.join("latest.json.sig");
    fs::write(&manifest_path, &raw_manifest)
        .map_err(|e| format!("failed to write '{}': {e}", manifest_path.display()))?;
    fs::write(&sig_path, format!("{sig_b64}\n"))
        .map_err(|e| format!("failed to write '{}': {e}", sig_path.display()))?;

    println!(
        "Signed manifest written to {} and {} ({} platforms, verified).",
        manifest_path.display(),
        sig_path.display(),
        manifest.platforms.len()
    );
    Ok(())
}

fn main() {
    let mut args = std::env::args().skip(1);
    let result = match args.next().as_deref() {
        Some("keygen") => cmd_keygen(args),
        Some("manifest") => cmd_manifest(args),
        _ => Err(String::from(
            "usage: sign_release <keygen --private-out <path> | manifest --bundle-dir <dir> --version <ver> --out-dir <dir>>",
        )),
    };
    if let Err(err) = result {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}
