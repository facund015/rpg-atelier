use crate::compendium::CompendiumEntry;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrencyWallet {
    #[serde(default)]
    pub cp: i64,
    #[serde(default)]
    pub sp: i64,
    #[serde(default)]
    pub ep: i64,
    #[serde(default)]
    pub gp: i64,
    #[serde(default)]
    pub pp: i64,
}

impl CurrencyWallet {
    pub fn is_zero(self) -> bool {
        self.cp == 0 && self.sp == 0 && self.ep == 0 && self.gp == 0 && self.pp == 0
    }

    pub fn clamped_non_negative(self) -> Self {
        Self {
            cp: self.cp.max(0),
            sp: self.sp.max(0),
            ep: self.ep.max(0),
            gp: self.gp.max(0),
            pp: self.pp.max(0),
        }
    }

    pub fn total_gp_value(self) -> f64 {
        (self.cp as f64) * 0.01
            + (self.sp as f64) * 0.1
            + (self.ep as f64) * 0.5
            + (self.gp as f64)
            + (self.pp as f64) * 10.0
    }

    pub fn can_afford(self, cost: Self) -> bool {
        let a = self.clamped_non_negative();
        let c = cost.clamped_non_negative();
        a.cp >= c.cp && a.sp >= c.sp && a.ep >= c.ep && a.gp >= c.gp && a.pp >= c.pp
    }

    pub fn checked_sub(self, cost: Self) -> Option<Self> {
        let a = self.clamped_non_negative();
        let c = cost.clamped_non_negative();
        if !a.can_afford(c) {
            return None;
        }
        Some(Self {
            cp: a.cp - c.cp,
            sp: a.sp - c.sp,
            ep: a.ep - c.ep,
            gp: a.gp - c.gp,
            pp: a.pp - c.pp,
        })
    }

    pub fn saturating_add(self, delta: Self) -> Self {
        let a = self.clamped_non_negative();
        let d = delta.clamped_non_negative();
        Self {
            cp: a.cp.saturating_add(d.cp),
            sp: a.sp.saturating_add(d.sp),
            ep: a.ep.saturating_add(d.ep),
            gp: a.gp.saturating_add(d.gp),
            pp: a.pp.saturating_add(d.pp),
        }
    }

    pub fn format_summary(self) -> String {
        let w = self.clamped_non_negative();
        let mut parts = Vec::new();
        for (amt, lbl) in [
            (w.pp, "pp"),
            (w.gp, "gp"),
            (w.ep, "ep"),
            (w.sp, "sp"),
            (w.cp, "cp"),
        ] {
            if amt > 0 {
                parts.push(format!("{amt} {lbl}"));
            }
        }
        if parts.is_empty() {
            String::from("0 gp")
        } else {
            parts.join(", ")
        }
    }
}

fn default_quantity() -> u32 {
    1
}

fn is_zero_i64(v: &i64) -> bool {
    *v == 0
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemStatBonuses {
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub ac: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub saving_throws: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub spell_attack: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub spell_save_dc: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub attack: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub damage: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub str: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub dex: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub con: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub int: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub wis: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub cha: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub str_set: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub dex_set: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub con_set: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub int_set: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub wis_set: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub cha_set: i64,
}

impl ItemStatBonuses {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    /// Reads passive item bonuses strictly from `data.bonuses` (never `data.ac_bonus`).
    pub fn from_compendium_data(obj: Option<&Map<String, Value>>) -> Self {
        let Some(bonuses) = obj.and_then(|m| m.get("bonuses")).and_then(Value::as_object) else {
            return Self::default();
        };
        let int_of = |key: &str| bonuses.get(key).and_then(Value::as_i64).unwrap_or(0);
        Self {
            ac: int_of("ac"),
            saving_throws: int_of("saving_throws"),
            spell_attack: int_of("spell_attack"),
            spell_save_dc: int_of("spell_save_dc"),
            attack: int_of("attack"),
            damage: int_of("damage"),
            str: int_of("str"),
            dex: int_of("dex"),
            con: int_of("con"),
            int: int_of("int"),
            wis: int_of("wis"),
            cha: int_of("cha"),
            str_set: int_of("str_set").max(0),
            dex_set: int_of("dex_set").max(0),
            con_set: int_of("con_set").max(0),
            int_set: int_of("int_set").max(0),
            wis_set: int_of("wis_set").max(0),
            cha_set: int_of("cha_set").max(0),
        }
    }

    pub fn format_summary(&self) -> String {
        let mut parts = Vec::new();
        let push_signed = |parts: &mut Vec<String>, label: &str, v: i64| {
            if v > 0 {
                parts.push(format!("{label} +{v}"));
            } else if v < 0 {
                parts.push(format!("{label} {v}"));
            }
        };
        push_signed(&mut parts, "AC", self.ac);
        push_signed(&mut parts, "Saves", self.saving_throws);
        push_signed(&mut parts, "Spell Atk", self.spell_attack);
        push_signed(&mut parts, "Spell DC", self.spell_save_dc);
        push_signed(&mut parts, "Atk", self.attack);
        push_signed(&mut parts, "Dmg", self.damage);
        for (label, set_v, add_v) in [
            ("STR", self.str_set, self.str),
            ("DEX", self.dex_set, self.dex),
            ("CON", self.con_set, self.con),
            ("INT", self.int_set, self.int),
            ("WIS", self.wis_set, self.wis),
            ("CHA", self.cha_set, self.cha),
        ] {
            if set_v > 0 {
                parts.push(format!("{label} = {set_v}"));
            }
            push_signed(&mut parts, label, add_v);
        }
        parts.join(", ")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InventoryItem {
    pub id: String,
    pub name: String,
    #[serde(default = "default_quantity")]
    pub quantity: u32,
    #[serde(default)]
    pub weight: f32,
    #[serde(default)]
    pub cost: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub rarity: String,
    #[serde(default)]
    pub equipped: bool,
    #[serde(default)]
    pub attuned: bool,
    #[serde(default)]
    pub requires_attunement: bool,
    #[serde(default)]
    pub damage_resistances: Vec<String>,
    #[serde(default)]
    pub damage_immunities: Vec<String>,
    #[serde(default, skip_serializing_if = "ItemStatBonuses::is_empty")]
    pub bonuses: ItemStatBonuses,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compendium_ref: Option<String>,
}

impl InventoryItem {
    /// Returns whether passive effects on this item are currently active
    /// (positive quantity, equipped, and attuned if attunement is required).
    pub fn is_active_effect(&self) -> bool {
        self.quantity > 0 && self.equipped && (!self.requires_attunement || self.attuned)
    }
}

fn sanitize_id_slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch == ' ' || ch == '_' || ch == '-' || ch == ':') && !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        String::from("item")
    } else {
        trimmed.to_string()
    }
}

fn canonical_defense_list(val: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(val) = val else {
        return out;
    };
    let push_one = |raw: &str, dest: &mut Vec<String>| {
        for part in raw.split([',', ';']) {
            let norm = part.trim().to_ascii_lowercase();
            if !norm.is_empty() && !dest.contains(&norm) {
                dest.push(norm);
            }
        }
    };
    if let Some(arr) = val.as_array() {
        for item in arr {
            if let Some(s) = item.as_str() {
                push_one(s, &mut out);
            }
        }
    } else if let Some(s) = val.as_str() {
        push_one(s, &mut out);
    }
    out
}

pub fn inventory_item_from_compendium(snapshot_id: &str, entry: &CompendiumEntry) -> InventoryItem {
    let obj = entry.data.as_object();
    let str_field = |key: &str| -> String {
        obj.and_then(|m| m.get(key))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_string()
    };
    let weight = obj
        .and_then(|m| m.get("weight"))
        .and_then(|v| {
            v.as_f64()
                .map(|f| f as f32)
                .or_else(|| v.as_i64().map(|n| n as f32))
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f32>().ok()))
        })
        .unwrap_or(0.0)
        .max(0.0);
    let cost = obj
        .and_then(|m| m.get("cost"))
        .and_then(|v| {
            v.as_str()
                .map(|s| s.trim().to_string())
                .or_else(|| v.as_i64().map(|n| format!("{n} gp")))
                .or_else(|| {
                    v.as_f64().map(|f| {
                        if f.fract() == 0.0 {
                            format!("{} gp", f as i64)
                        } else {
                            format!("{f} gp")
                        }
                    })
                })
        })
        .unwrap_or_default();
    let category = {
        let display = str_field("category");
        if !display.is_empty() {
            display
        } else {
            let it = str_field("item_type");
            if it.is_empty() {
                String::new()
            } else {
                it.split(['_', '-', ' '])
                    .filter(|p| !p.is_empty())
                    .map(|p| {
                        let mut chars = p.chars();
                        match chars.next() {
                            Some(first) => {
                                let mut s = first.to_uppercase().to_string();
                                s.push_str(chars.as_str());
                                s
                            }
                            None => String::new(),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            }
        }
    };
    let rarity = str_field("rarity");
    let attunement_req = str_field("attunement_requirement");
    let requires_attunement = !attunement_req.is_empty()
        || obj
            .and_then(|m| {
                m.get("requires_attunement")
                    .or_else(|| m.get("attunement"))
            })
            .is_some_and(|v| match v {
                Value::Bool(b) => *b,
                Value::String(s) => {
                    let low = s.trim().to_ascii_lowercase();
                    !low.is_empty() && low != "false" && low != "no" && low != "none"
                }
                _ => false,
            });
    let damage_resistances =
        canonical_defense_list(obj.and_then(|m| m.get("damage_resistances")));
    let damage_immunities = canonical_defense_list(obj.and_then(|m| m.get("damage_immunities")));
    let description = {
        let base = {
            let desc = str_field("description");
            if desc.is_empty() {
                entry.summary.trim().to_string()
            } else {
                desc
            }
        };
        if !attunement_req.is_empty()
            && !base
                .to_ascii_lowercase()
                .contains(&attunement_req.to_ascii_lowercase())
        {
            if base.is_empty() {
                format!("Requires attunement ({attunement_req}).")
            } else {
                format!("Requires attunement ({attunement_req}). {base}")
            }
        } else {
            base
        }
    };

    InventoryItem {
        id: format!("inv_{}", sanitize_id_slug(snapshot_id)),
        name: entry.name.clone(),
        quantity: 1,
        weight,
        cost,
        category,
        rarity,
        equipped: false,
        attuned: false,
        requires_attunement,
        damage_resistances,
        damage_immunities,
        bonuses: ItemStatBonuses::from_compendium_data(obj),
        description,
        compendium_ref: Some(snapshot_id.to_string()),
    }
}

pub fn extract_inventory(sheet_json: &str) -> Vec<InventoryItem> {
    let Ok(obj) = serde_json::from_str::<Map<String, Value>>(sheet_json) else {
        return Vec::new();
    };
    let Some(arr) = obj.get("sheet_inventory").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|v| serde_json::from_value::<InventoryItem>(v.clone()).ok())
        .filter(|item| !item.name.trim().is_empty() && item.quantity > 0)
        .collect()
}

pub fn set_inventory(sheet_json: &str, items: &[InventoryItem]) -> Option<String> {
    let mut obj = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
    let clean: Vec<InventoryItem> = items
        .iter()
        .filter(|i| !i.name.trim().is_empty() && i.quantity > 0)
        .cloned()
        .collect();
    obj.insert(
        String::from("sheet_inventory"),
        serde_json::to_value(clean).ok()?,
    );
    serde_json::to_string(&Value::Object(obj)).ok()
}

pub fn upsert_inventory_in_map(sheet: &mut Map<String, Value>, mut item: InventoryItem) {
    if item.name.trim().is_empty() || item.quantity == 0 {
        return;
    }
    if item.id.trim().is_empty() {
        item.id = format!("custom_{}", sanitize_id_slug(&item.name));
    }
    let mut items: Vec<InventoryItem> = sheet
        .get("sheet_inventory")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| serde_json::from_value::<InventoryItem>(v.clone()).ok())
                .filter(|i| !i.name.trim().is_empty() && i.quantity > 0)
                .collect()
        })
        .unwrap_or_default();

    let match_idx = items.iter().position(|existing| {
        existing.id == item.id
            || (item.compendium_ref.is_some() && existing.compendium_ref == item.compendium_ref)
            || (item.compendium_ref.is_none()
                && existing.compendium_ref.is_none()
                && existing.name.eq_ignore_ascii_case(item.name.trim()))
    });

    if let Some(idx) = match_idx {
        items[idx].quantity = items[idx].quantity.saturating_add(item.quantity);
        if items[idx].bonuses.is_empty() && !item.bonuses.is_empty() {
            items[idx].bonuses = item.bonuses;
        }
    } else {
        let base_id = item.id.clone();
        let mut suffix = 2usize;
        while items.iter().any(|existing| existing.id == item.id) {
            item.id = format!("{base_id}_{suffix}");
            suffix += 1;
        }
        items.push(item);
    }

    if let Ok(val) = serde_json::to_value(items) {
        sheet.insert(String::from("sheet_inventory"), val);
    }
}

pub fn upsert_inventory_item(sheet_json: &str, item: InventoryItem) -> Option<String> {
    let mut obj = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
    upsert_inventory_in_map(&mut obj, item);
    serde_json::to_string(&Value::Object(obj)).ok()
}

pub fn remove_inventory_item(sheet_json: &str, item_id: &str) -> Option<String> {
    let mut items = extract_inventory(sheet_json);
    let before = items.len();
    items.retain(|i| i.id != item_id);
    if items.len() == before {
        return None;
    }
    set_inventory(sheet_json, &items)
}

/// Transfers `qty` units of `item_id` from `from_json` to `to_json`,
/// returning `(updated_from_json, updated_to_json, item_name, moved_qty)`.
pub fn transfer_inventory_item(
    from_json: &str,
    to_json: &str,
    item_id: &str,
    qty: u32,
) -> Option<(String, String, String, u32)> {
    if qty == 0 {
        return None;
    }
    let mut from_items = extract_inventory(from_json);
    let pos = from_items.iter().position(|i| i.id == item_id)?;
    let available = from_items[pos].quantity;
    if available == 0 {
        return None;
    }
    let move_qty = qty.min(available);
    let mut moved_item = from_items[pos].clone();
    moved_item.quantity = move_qty;
    moved_item.equipped = false;
    moved_item.attuned = false;
    let moved_name = moved_item.name.clone();

    if available > move_qty {
        from_items[pos].quantity -= move_qty;
    } else {
        from_items.remove(pos);
    }

    let next_from = set_inventory(from_json, &from_items)?;
    let next_to = upsert_inventory_item(to_json, moved_item)?;
    Some((next_from, next_to, moved_name, move_qty))
}

pub fn extract_currency(sheet_json: &str) -> CurrencyWallet {
    let Ok(obj) = serde_json::from_str::<Map<String, Value>>(sheet_json) else {
        return CurrencyWallet::default();
    };
    obj.get("currency")
        .and_then(|v| serde_json::from_value::<CurrencyWallet>(v.clone()).ok())
        .map(CurrencyWallet::clamped_non_negative)
        .unwrap_or_default()
}

pub fn set_currency(sheet_json: &str, wallet: CurrencyWallet) -> Option<String> {
    let mut obj = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
    obj.insert(
        String::from("currency"),
        serde_json::to_value(wallet.clamped_non_negative()).ok()?,
    );
    serde_json::to_string(&Value::Object(obj)).ok()
}

pub fn transfer_currency(
    from_json: &str,
    to_json: &str,
    amount: CurrencyWallet,
) -> Option<(String, String)> {
    let clean_amt = amount.clamped_non_negative();
    if clean_amt.is_zero() {
        return None;
    }
    let from_wallet = extract_currency(from_json);
    let next_from_wallet = from_wallet.checked_sub(clean_amt)?;
    let to_wallet = extract_currency(to_json);
    let next_to_wallet = to_wallet.saturating_add(clean_amt);
    let next_from = set_currency(from_json, next_from_wallet)?;
    let next_to = set_currency(to_json, next_to_wallet)?;
    Some((next_from, next_to))
}

pub fn total_carried_weight(items: &[InventoryItem]) -> f32 {
    items
        .iter()
        .map(|i| i.weight.max(0.0) * (i.quantity as f32))
        .sum()
}

pub fn attuned_count(items: &[InventoryItem]) -> usize {
    items
        .iter()
        .filter(|i| i.quantity > 0 && i.attuned)
        .count()
}

/// Returns `(item_name, added_quantity)` for any inventory items newly added or increased
/// between `before_json` and `after_json`.
pub fn diff_inventory_additions(before_json: &str, after_json: &str) -> Vec<(String, u32)> {
    let before = extract_inventory(before_json);
    let after = extract_inventory(after_json);
    let mut additions = Vec::new();
    for item in &after {
        let prev_qty: u32 = before
            .iter()
            .filter(|b| b.id == item.id)
            .map(|b| b.quantity)
            .sum();
        if item.quantity > prev_qty {
            additions.push((item.name.clone(), item.quantity - prev_qty));
        }
    }
    additions
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn currency_wallet_math_and_transfers_work() {
        let w = CurrencyWallet {
            cp: 50,
            sp: 10,
            ep: 2,
            gp: 15,
            pp: 1,
        };
        // 0.5 + 1.0 + 1.0 + 15.0 + 10.0 = 27.5
        assert!((w.total_gp_value() - 27.5).abs() < 1e-4);
        assert_eq!(w.format_summary(), "1 pp, 15 gp, 2 ep, 10 sp, 50 cp");

        let from = set_currency("{}", w).unwrap();
        let to = set_currency(
            "{}",
            CurrencyWallet {
                gp: 3,
                ..Default::default()
            },
        )
        .unwrap();

        // Reject overdraft.
        assert!(transfer_currency(
            &from,
            &to,
            CurrencyWallet {
                gp: 20,
                ..Default::default()
            }
        )
        .is_none());

        let (next_from, next_to) = transfer_currency(
            &from,
            &to,
            CurrencyWallet {
                gp: 5,
                sp: 4,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(extract_currency(&next_from).gp, 10);
        assert_eq!(extract_currency(&next_from).sp, 6);
        assert_eq!(extract_currency(&next_to).gp, 8);
        assert_eq!(extract_currency(&next_to).sp, 4);
    }

    #[test]
    fn inventory_stacking_transfer_and_diff_work() {
        let entry = CompendiumEntry {
            id: String::from("item_potion"),
            name: String::from("Restorative Vial"),
            category: String::from("items"),
            tags: vec![],
            summary: String::from("Restores vigor."),
            data: json!({
                "item_type": "Potion",
                "rarity": "Common",
                "weight": 0.5,
                "cost": "50 gp"
            }),
            sheet_patch: None,
        };
        let item = inventory_item_from_compendium("pack:item_potion", &entry);
        let sheet1 = upsert_inventory_item("{}", item.clone()).unwrap();
        let sheet2 = upsert_inventory_item(&sheet1, item).unwrap();
        let items = extract_inventory(&sheet2);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].quantity, 2);
        assert!((total_carried_weight(&items) - 1.0).abs() < 1e-4);

        let adds = diff_inventory_additions("{}", &sheet2);
        assert_eq!(adds, vec![(String::from("Restorative Vial"), 2)]);

        let (sender_after, recv_after, name, moved) =
            transfer_inventory_item(&sheet2, "{}", &items[0].id, 1).unwrap();
        assert_eq!(name, "Restorative Vial");
        assert_eq!(moved, 1);
        assert_eq!(extract_inventory(&sender_after)[0].quantity, 1);
        assert_eq!(extract_inventory(&recv_after)[0].quantity, 1);
        assert!(!extract_inventory(&recv_after)[0].equipped);
    }

    #[test]
    fn active_effect_gates_on_equipped_and_attuned() {
        let mut item = InventoryItem {
            id: String::from("amulet"),
            name: String::from("Frost Ward"),
            quantity: 1,
            weight: 1.0,
            cost: String::from("500 gp"),
            category: String::from("Wondrous"),
            rarity: String::from("Rare"),
            equipped: false,
            attuned: false,
            requires_attunement: true,
            damage_resistances: vec![String::from("cold")],
            damage_immunities: vec![],
            bonuses: ItemStatBonuses::default(),
            description: String::new(),
            compendium_ref: None,
        };
        assert!(!item.is_active_effect());
        item.equipped = true;
        assert!(!item.is_active_effect());
        item.attuned = true;
        assert!(item.is_active_effect());
    }

    #[test]
    fn item_stat_bonuses_parse_ignore_ac_bonus_and_legacy_json_loads() {
        let entry = CompendiumEntry {
            id: String::from("lantern_shield"),
            name: String::from("Lantern Shield"),
            category: String::from("items"),
            tags: vec![],
            summary: String::new(),
            data: serde_json::json!({
                "item_type": "shield",
                "ac_bonus": 2,
                "requires_attunement": true,
                "bonuses": {
                    "ac": 1,
                    "saving_throws": 1,
                    "spell_attack": 2,
                    "spell_save_dc": 2,
                    "str_set": 19,
                    "con": 2,
                    "dex_set": -3
                }
            }),
            sheet_patch: None,
        };
        let item = inventory_item_from_compendium("syn:lantern_shield", &entry);
        assert_eq!(item.bonuses.ac, 1);
        assert_eq!(item.bonuses.saving_throws, 1);
        assert_eq!(item.bonuses.spell_attack, 2);
        assert_eq!(item.bonuses.spell_save_dc, 2);
        assert_eq!(item.bonuses.str_set, 19);
        assert_eq!(item.bonuses.con, 2);
        assert_eq!(item.bonuses.dex_set, 0);
        assert!(!item.equipped);
        assert!(!item.attuned);
        assert_eq!(
            item.bonuses.format_summary(),
            "AC +1, Saves +1, Spell Atk +2, Spell DC +2, STR = 19, CON +2"
        );

        let legacy_json = serde_json::json!({
            "id": "old_cloak",
            "name": "Old Cloak",
            "quantity": 1,
            "equipped": true
        });
        let legacy: InventoryItem = serde_json::from_value(legacy_json).unwrap();
        assert!(legacy.bonuses.is_empty());
        let encoded = serde_json::to_value(&legacy).unwrap();
        assert!(encoded.get("bonuses").is_none());

        let weapon_entry = CompendiumEntry {
            id: String::from("frost_blade"),
            name: String::from("Frost Blade"),
            category: String::from("items"),
            tags: vec![],
            summary: String::new(),
            data: serde_json::json!({
                "item_type": "weapon",
                "bonuses": {
                    "attack": 2,
                    "damage": 2
                }
            }),
            sheet_patch: None,
        };
        let weapon = inventory_item_from_compendium("syn:frost_blade", &weapon_entry);
        assert_eq!(weapon.bonuses.attack, 2);
        assert_eq!(weapon.bonuses.damage, 2);
        assert_eq!(weapon.bonuses.format_summary(), "Atk +2, Dmg +2");
    }
}
