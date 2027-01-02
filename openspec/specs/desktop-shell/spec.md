# desktop-shell Specification

## Purpose

Provides the native OS GPU-rendered desktop application window for creating or opening local campaigns and executing interactive dice rolls without any WebView dependency.

## Requirements

### Requirement: Launch native desktop window without WebView
The application SHALL start a native GPU-accelerated main window on macOS ARM, Windows 11, and Linux without embedding a browser or WebView runtime for the Launcher, battlemap canvas, HUD, drawers, or character sheets. As an optional, feature-gated exception per `DEC-014`, the application MAY launch a separate, short-lived, on-demand native OS WebView subprocess strictly for third-party sign-in before `eframe::run_native`, closing and exiting the subprocess as soon as sign-in completes or is cancelled so the main process retains zero WebView runtime.

#### Scenario: Starting the desktop application
- **WHEN** the user launches the application binary normally
- **THEN** a native GPU-accelerated window opens showing the campaign start controls and ready status with no embedded browser or WebView runtime

#### Scenario: Launching the temporary sign-in WebView subprocess on demand
- **WHEN** the user triggers opt-in third-party sign-in with the sign-in WebView feature enabled
- **THEN** a short-lived subprocess opens a visible native OS WebView window strictly for authentication, closes automatically when sign-in succeeds or is cancelled, prints only a non-secret status result, and leaves the main VTT process free of any WebView runtime

### Requirement: Create or open a campaign from the desktop shell
The application SHALL require selecting a valid system pack and module options or preset before creating a campaign (auto-assigning a local database path unless specified), and SHALL open campaigns and decode battlemap images asynchronously off the UI thread with progress, Cancel controls, and stale-generation guards while restoring persisted system configuration.

#### Scenario: Creating a campaign in the UI
- **WHEN** the user enters a campaign name, leaves the system pack unselected initially, then selects `D&D 5e` and confirms creation with its default edition preset
- **THEN** `Create Campaign` remains disabled until a system pack is selected, and confirming creates the system-formatted database, records it in the saved campaigns list, and opens the active campaign workspace

#### Scenario: Creating a campaign with a chosen D&D edition preset in the UI
- **WHEN** the user enters a campaign name, selects `D&D 5e`, chooses either the `D&D 5e (2014)` or `D&D 5.5e (2024)` setup preset in `System Modules`, and confirms creation
- **THEN** `Create Campaign` stays disabled until a system pack and valid setup selection exist, and confirming creates the campaign database storing the selected `edition` in `system_config` and opens the active campaign workspace

#### Scenario: Creating a campaign with a chosen modular system pack in the UI
- **WHEN** the user enters a campaign name, selects `Cortex Prime`, applies a one-click preset or adjusts `System Modules` checkboxes or selectors (keeping setup valid), and confirms creation
- **THEN** `Create Campaign` stays disabled with an inline validation prompt while any module cardinality constraint is violated, and valid confirmation creates the modular SQLite database, records it in the saved campaigns list, and restores its assembled pack schema on create and reopen

#### Scenario: Opening a campaign and decoding a battlemap asynchronously without freezing the UI
- **WHEN** the Game Master opens an existing campaign (or drops/switches a scene battlemap) containing image bytes to decode
- **THEN** the UI thread remains responsive and displays a loading indicator with a `Cancel` action while SQLite opening, asset reading, and RGBA decoding run on a background worker thread, stale completions after cancellation or opening another campaign are ignored, and valid decoded `ColorImage` data uploads cleanly to GPU texture on the UI thread

### Requirement: Submit dice rolls and record them in the session log
The application SHALL allow the user to enter a dice expression in an open campaign, view individual rolled dice and totals immediately, persist the roll to the campaign log with a UTC timestamp, display log timestamps converted to the client's local OS timezone, and render roll entries with clear visual hierarchy (action/challenge header, primary total/verdict/effect outcome, styled kept/unkept/excluded die breakdown, and secondary expression details).

#### Scenario: Rolling dice from the session panel
- **WHEN** the user enters `2d20kh1+5` in the active campaign dice input and triggers a roll
- **THEN** the application appends the evaluated roll outcome to the session log, saves it locally, and renders the primary total, kept vs. unkept die breakdown, and expression details in the HUD log

### Requirement: Display battlemap canvas alongside session side panel
When a campaign is open or a remote lobby is connected, the application SHALL display a full-bleed battlemap canvas overlaid with non-overlapping floating HUD pills, a collapsible `Dice & Session Log` bar anchored below the Hosting/Connected HUD (showing only dice input and the latest log entry when collapsed, and a scrollable history when expanded), and a right drawer (`[Play | Characters]` for GM; direct `Characters` view without a `Play` tab for connected players).

#### Scenario: Opening a campaign displays the tabletop workspace
- **WHEN** the user creates or opens a campaign in the desktop application
- **THEN** the central area renders the full-bleed battlemap canvas with floating navigation, lobby, collapsible dice/session-log, and tool pills while the collapsible right drawer keeps uniform-width scene/token controls and character sheets accessible

#### Scenario: Top HUD bars avoid overlap across narrow and wide viewports
- **WHEN** a hosted or joined session runs across narrow, medium, or wide window sizes with long campaign names, player names, or roll status messages
- **THEN** the top-left, top-right, and dice-log HUD bars never intersect each other and stay bounded within the canvas viewport

### Requirement: Provide GM Host and Player Join lobby controls in the desktop shell
The application SHALL provide lobby controls on the Launcher and in-session top-right HUD allowing a Game Master to host, copy, and inspect a persistent Lobby ID in a hover popup, or allowing a player without a local campaign file to join a hosted session using their active profile without duplicating in-flight join requests while offering a Cancel action during connection.

#### Scenario: Hosting and displaying connected peers
- **WHEN** the Game Master activates Host Lobby on an open campaign
- **THEN** the interface shows a `Copy ID` action with a persistent selectable hover popup for the Lobby ID and the list of connected players

#### Scenario: Joining as a remote player
- **WHEN** a user enters a Lobby ID and activates Join Lobby with an active profile selected
- **THEN** all manual and saved-lobby join controls stay disabled and a Cancel control is shown until connection completes, fails, or is cancelled, and upon connecting the desktop shell enters the live tabletop workspace while authenticating with the active profile and disabling GM-only editing controls

#### Scenario: Canceling an in-flight join attempt from the Launcher
- **WHEN** a user activates Cancel while `is_joining_lobby()` is true
- **THEN** the client aborts the active connection attempt, clears `pending_join_id`, updates `status_message` to `"Connection cancelled."`, and immediately re-enables `Join Lobby`, saved-lobby `Join` buttons, and `Change Role`

### Requirement: Display saved lobbies for one-click player rejoining
When not connected to a remote lobby or hosting, the application SHALL display previously joined lobbies with one-click Join and Remove controls so players do not need to re-enter a Lobby ID across sessions.

#### Scenario: Rejoining a saved lobby in one click
- **WHEN** a returning player clicks Join next to a saved campaign entry
- **THEN** the application uses the currently active profile and the saved Lobby ID, disables all join controls while connecting, and initiates connection to the Game Master's lobby

### Requirement: Present a unified campaign and lobby Launcher view
When no campaign is open or remote lobby connected, the application SHALL render a centered Launcher showing either the role selector (`GM` vs. `Player / Co-GM`) or the role-scoped menus (`GM Character Vault` + `Saved Campaigns` or inline `Campaign Workspace`; `Active Profile`, `Local Characters`, and `Saved Lobbies` or inline `Join P2P Session`) with a `Change Role` action.

#### Scenario: Returning to Launcher on idle or close
- **WHEN** the application starts with no active campaign or the user clicks `Main Menu`, leaves a lobby, or closes the window while a campaign or remote session is open
- **THEN** the window returns cleanly to the Launcher view (starting on role selection at app launch, or preserving the active session's role when returning from a session) without exiting the application or showing an empty grid canvas

### Requirement: Separate GM and Player/Co-GM workflows from a startup role selector
When the application starts with no role selected, the Launcher SHALL prompt the user to choose between Game Master (`GM`) and `Player / Co-GM` (noting that peers join as Player by default and unlock Co-GM controls when promoted by the campaign Host), display only the menus belonging to the chosen role once selected, and provide a control inside the role Launcher header to return to the role selector and switch roles.

#### Scenario: Choosing GM displays only campaign workspace and saved campaigns
- **WHEN** the user starts on the role selector and selects Game Master (`GM`)
- **THEN** the Launcher displays `GM Character Vault` and either `Saved Campaigns` with its `+` (`New Campaign`) modal trigger (when saved campaigns exist) or inline `Campaign Workspace` (when empty), hides player profile and lobby join cards, and shows a `Change Role` action to return to the role selector

#### Scenario: Choosing Player/Co-GM displays only profile and lobby join menus
- **WHEN** the user returns to the role selector via `Change Role` and selects `Player / Co-GM`
- **THEN** the Launcher displays Host-granted Co-GM delegation text alongside the `Active Profile` bar, `Local Characters`, and either `Saved Lobbies` with its `+` (`Join Lobby`) modal trigger (when saved lobbies exist) or inline `Join P2P Session` (when empty), while hiding GM campaign creation and saved campaign cards

### Requirement: Manage and switch active user profile from the Launcher
When on the Launcher, the application SHALL display a compact Active Profile bar showing the current profile's display name and accent color swatch alongside a one-click switcher and a quick Create / Edit / Remove modal (exposing each profile's persistent P2P ID only via a persistent selectable `Copy ID` hover popup inside the Manage modal, hidden from the main menu), and shall surface peer accent colors in the active session HUD and `Lobby Peers` list.

#### Scenario: Creating and editing a profile in the Launcher modal
- **WHEN** the user opens the profile modal from the Launcher Active Profile bar, creates or edits a profile with a display name and swatch color, and saves
- **THEN** the Launcher Active Profile bar updates immediately to show the new active profile's name and color swatch and persists the change to disk

#### Scenario: Using active profile automatically in session HUD and peer list
- **WHEN** a player joins a lobby using their active profile
- **THEN** their connected HUD pill, default dice actor label, and `Lobby Peers` drawer entry reflect their active profile display name and accent color without manual per-join nickname entry

### Requirement: Display saved campaigns as Launcher cards for one-click opening
When not hosting or connected to a campaign, the application SHALL display previously created or opened campaigns as Launcher cards with one-click `Open` and non-destructive `Remove` controls.

#### Scenario: Opening and removing a saved campaign card
- **WHEN** the Game Master clicks `Open` on a saved campaign card
- **THEN** the application opens that campaign's SQLite database directly without requiring manual filename entry, and clicking `Remove` removes the card from the Launcher while preserving the SQLite file on disk

### Requirement: Apply the Modern Dark Atelier theme, typography, and monochrome icons
The application SHALL initialize a cohesive dark obsidian slate theme with warm brass primary and sapphire secondary accents, shared layout/sizing/radius tokens, bundled sans and monospace fonts, and monochrome vector icons across all Launcher, HUD, and drawer controls without embedding a WebView.

#### Scenario: Startup initializes design language and monospace data styling
- **WHEN** the desktop window launches on macOS ARM, Windows 11, or Linux
- **THEN** panels, full-width cards, form inputs, color swatches, floating HUD pills, buttons, and monospace technical values (Lobby IDs, dice rolls, zoom/distance readouts) render with uniform margins, radii, and crisp vector glyphs

### Requirement: Inspect, edit, link, and roll character sheets from the session drawer
Users SHALL browse and edit permitted actor sheets (live or cached offline), preview/manage active pool traits and trigger Contests via compact roll drop-downs beneath the character name section, configure GM opposition via a context-filtered `Challenge` drop-down with structured roll summaries, and let the GM resolve reconnect draft conflicts.

#### Scenario: Triggering a scripted D&D check roll from the Characters drawer tab
- **WHEN** a user opens the `Characters` view in a `"dnd5e"` campaign, selects an actor they own (or any actor as GM), picks `Advantage` from the `Mode` drop-down and an ability or skill check from the grouped `Check` drop-down directly beneath the character name section, and clicks `Roll`
- **THEN** the client evaluates the scripted check formula using the actor's live sheet values, appends the evaluated roll outcome to the session log, and syncs it across connected peers

#### Scenario: GM raises queued opposition and targeted player resolves with chosen traits
- **WHEN** the GM selects a challenge type from the `Challenge` drop-down in the `Play` tab (`Opposition Queue`)—displaying only fields relevant to that challenge type (such as Challenge Pool dice, Opposition Traits for difficulty rolls, Subject Level for level-based DCs, or custom `Dice` / `Target Value` inputs)—and clicks `Roll` targeting `"All Characters"` or a specific character
- **THEN** the host logs and pushes each challenge to the queue, both the GM queue and the targeted character's `Characters` drawer display queued roll summaries using the structured roll formatter (totals, target/effect pills, and die chips) without exposing GM opposition controls on player sheets, and rolling against `#1` evaluates chosen traits against the target and dequeues `#1` cleanly

#### Scenario: Previewing and clearing active Cortex pool traits before rolling
- **WHEN** a user opens a character sheet in a pool-based system such as `"cortex"` with active attributes, values, distinctions, temporary assets, or extra SFX dice toggled across sections
- **THEN** the `Checks & Rolls` card displays a live `Selected Pool (<count>)` preview listing each active trait label and die expression, the active roll mode, and any queued `#1` target context, and lets permitted users deselect individual chips or click `Clear Pool`

#### Scenario: Player or GM pushes and escalates Contests via the opposition queue
- **WHEN** a player or GM checks `Push roll as Contest` and triggers an eligible actor roll from the `Mode` and `Check` drop-downs
- **THEN** the host logs the roll, enqueues the Contest target while hiding self-pushed contests on the challenger's sheet, and routes winning replies against queued Contests back to the original challenger

#### Scenario: Rolling Pathfinder strikes, recovery checks, and GM level-based DCs from the drawer
- **WHEN** the GM creates a `"pathfinder"` campaign using a setup preset, raises a level-based or simple DC to the `Opposition Queue`, and a player or GM edits proficiencies or conditions and rolls a Strike, skill, or recovery check against `#1`
- **THEN** the queue logs the GM static DC target, the character check resolves with `Crit Pass`, `Pass`, `Fail`, or `Crit Fail` against `#1`, and the resolved challenge dequeues cleanly

#### Scenario: Player edits offline character draft from Launcher and GM resolves reconnect conflict
- **WHEN** a disconnected player opens `Offline Sheet` on a Saved Lobby in the Player Launcher to enter the dedicated offline character sheet menu (with a `Character` dropdown selector and `Back` button to return to the Player section), modifies permitted sheet fields or discards changes, reconnects to a GM session whose canonical revision changed in the meantime, and the GM clicks `Accept Draft`, `Merge (3-Way)`, or `Reject`
- **THEN** reconnect automatically submits dirty drafts, non-conflicting drafts fast-forward silently, and conflicted drafts appear in the GM conflict review card until resolved into canonical SQLite state and broadcast back to clear `dirty`

### Requirement: Manage the campaign map library from the Maps popup
The desktop shell SHALL provide a `Maps` button in the `Play` tab opening a modal for the campaign map library, showing `World`/`Zone` maps with compressed thumbnails (`<= 160x160`), an OS file picker (`Browse...`), renaming, an `Edit` button for default grid settings used by new placements, deletion with confirmation, and `Add to Scene`.

#### Scenario: Adding, previewing, placing, renaming, and deleting campaign maps from the Maps popup
- **WHEN** the GM clicks `Maps` in the `Play` tab, imports a gridless `World` map and a gridded `Zone` map via `Browse...` or path/drop, deletes the original files from disk, clicks `Add to Scene` on both maps, renames one, and deletes an unused map
- **THEN** the modal displays cached compressed thumbnails (`<= 160x160`), cloned map assets stay intact after original deletion, both placed maps render on the active scene, and renames and deletions persist across reopen

### Requirement: Manage named multi-map scenes and selected-map controls in the desktop shell
The desktop shell SHALL add a `Scenes` button beside `Maps` opening a modal to create, rename, switch, delete with confirmation (keeping at least one scene), and reorder, focus, or remove active placements. Double-clicking a placed map as GM SHALL open a floating menu offering `Move tokens with map`, `Bring Forward`/`Send Back`, `Scale`, per-placement `Grid`, `Remove from Scene`, and `Done`.

#### Scenario: Creating, switching, renaming, and deleting multi-map scenes from the Scenes popup
- **WHEN** the GM opens `Scenes` beside `Maps`, creates named scenes `Tavern Hall` and `Lower Vault`, places maps into them, switches between scenes, renames one, and deletes another with confirmation
- **THEN** switching isolates each scene's placed maps, tokens, and saved camera, renaming persists immediately, and deleting removes only the selected scene while preserving at least one remaining scene

#### Scenario: Adjusting layer order, scale, grid calibration, and placement removal from the selected-map menu
- **WHEN** the GM double-clicks a placed map on the canvas and adjusts `Scale`, clicks `Bring Forward` or `Send Back`, edits `Grid` settings, and finally clicks `Remove from Scene`
- **THEN** the canvas reflects updated scale, draw order, and grid calibration only for that placed copy without altering other copies or the library map defaults, and `Remove from Scene` removes only that placement while keeping the map in the library

### Requirement: Manage local compendium packs and browse entries in the desktop shell
The application SHALL provide a top-layer `Compendium Manager` modal overlay to browse and multi-select local JSON compendium folders or `.zip` archives (or drag-and-drop them) so they copy into the OS-standard compendiums directory, inspect/open that folder, reload, and remove imported packs, plus a top-layer searchable `Compendium Browser` modal overlay filtered to the active campaign or character's `system_id` and `edition` for inspecting entries and copying snapshots into play.

#### Scenario: Importing packs via the file explorer and inserting an entry snapshot from the Compendium Browser
- **WHEN** the user selects one or more valid compendium folders or `.zip` archives in the `Compendium Manager` modal overlay, opens the `Compendium Browser` modal overlay, filters by category and search text, and clicks `Add to Campaign` or `Add to Character`
- **THEN** the manager copies the selected packs into the default OS compendiums directory and displays their entry counts, and the browser shows matching entries above a dimmed full-screen backdrop that blocks underlying input and inserts a self-contained snapshot into the active target without blocking the UI thread


### Requirement: Build and manage standalone local characters from the Player Launcher
The application SHALL provide a `Local Characters` workspace inside the `Player / Co-GM` Launcher allowing players to create, edit, duplicate, and delete standalone offline characters using the system pack sheet renderer and mounted local compendium browser (with manual freeform fallback when no compendium is mounted).

#### Scenario: Creating an offline character in the Player Launcher with compendium lookup
- **WHEN** a user opens `Player / Co-GM`, switches to `Local Characters`, clicks `New Character`, selects `D&D 5e` with the `D&D 5e (2014)` preset, edits sheet fields or picks entries from a mounted compendium, and saves
- **THEN** the new character appears in the profile's Local Characters list with live derived stat previews and persists across restarts

### Requirement: Link, push, and pull vault characters inside live campaign sessions
When connected to a hosted lobby (or in a GM's open local campaign), the application SHALL support creating or linking a compatible vault character to an owned actor, syncing linked updates automatically on open/connect and live broadcasts, showing sync status (`Synced`, `Local Ahead`, `Campaign Ahead`, `Diverged`, `Syncing...`), and offering explicit `Push to Campaign` and `Pull to Vault` controls.

#### Scenario: Linking a vault character and syncing updates with a campaign actor
- **WHEN** a connected player creates or links an offline vault character in a campaign, edits it offline between sessions, and reconnects (or triggers `Push to Campaign` / `Pull to Vault`)
- **THEN** the UI displays the accurate sync status, automatically submits offline changes (or pulls non-conflicting GM updates) through GM authority, and updates `last_synced_rev` and the local vault copy once accepted or pulled

### Requirement: Import D&D Beyond characters into the Local Characters vault with post-import review
The application SHALL provide an `Import from D&D Beyond` modal inside the `Local Characters` workspace supporting both Public URL/ID fetch (with progress indicator and `Cancel`) and local `.json` file upload, presenting an editable post-import review summary (detected edition, mapped core stats, and import warnings) before saving the character into the Offline Character Vault.

#### Scenario: Reviewing and saving an imported D&D Beyond character in the UI
- **WHEN** a user opens `Import from D&D Beyond`, selects a valid local `.json` export (or completes a Public URL fetch), inspects the detected edition, core stat preview, and warning list, and clicks `Save to Vault`
- **THEN** the imported character is persisted in the active profile's Offline Character Vault and opens cleanly in the character editor for further adjustments or campaign linking

### Requirement: Display and label character-derived snapshots in the Compendium Browser
The desktop shell SHALL label `campaign-characters` snapshots clearly as `Character-derived` in the Compendium Browser list and preview header, include `"character-derived"` in search matching, support the `actions` category for filtering, previewing, and applying to characters, hide manual `Remove` on derived entries with an auto-sync note, and auto-reconcile snapshots on campaign open and every GM-side PC mutation.

#### Scenario: Browsing, filtering, searching, and applying a character-derived snapshot
- **WHEN** a user opens the Compendium Browser on Campaign Snapshots, searches `"character-derived"` or filters by `Actions` or `Spells`, inspects `Iron Slash`, and clicks `Add to Character` on another editable PC
- **THEN** derived rows display a `Character-derived` label separately from external pack snapshots, the preview displays `Character-derived` source metadata with no manual `Remove` button and an auto-sync note, and `Add to Character` applies the entry cleanly

#### Scenario: Automatically updating campaign snapshots after PC changes in the desktop shell
- **WHEN** the GM opens an existing campaign or imports, creates, edits, syncs from D&D Beyond, resolves a draft conflict for, or deletes a PC
- **THEN** the campaign's `Character-derived` snapshots reflect the updated PC set immediately without manual refresh while preserving external and manually added snapshots

### Requirement: Standardize Compendium Browser v2 previews, edition-safe apply, and vault roll parity
The desktop shell SHALL render v2 compendium fields (falling back on pre-v2 saved snapshots), show feat `effects` alongside `description`, provide dedicated `"traits"` and `"actions"` previews, and format `damage_parts`/`upcast_scaling`. It SHALL group `spell_level: None` under `"Other Spells"`, keep 2014 sheets out of 2024 UI, render populated `subclass`, align editable-actor fallback, and apply roll mode in vault rolls.

#### Scenario: Previewing v2 entries and separating missing spell levels from cantrips
- **WHEN** a user previews a v2 feat with both `description` and `effects`, an `"actions"` or `"traits"` entry with `damage_parts`, or a spell carrying `upcast_scaling`, and views a sheet containing a spell whose `spell_level` is `None`
- **THEN** the preview displays both feat `description` and `effects`, renders formatted `damage_parts`/`upcast_scaling` and dedicated `"traits"`/`"actions"` sections, and the spellcasting card places the `None`-level spell under `"Other Spells"` rather than `"Cantrips"`

#### Scenario: Edition-safe species apply, writable-actor fallback, and vault roll mode parity
- **WHEN** a user applies a species entry to a 2014 sheet, clicks `Add to Character` while a read-only actor is selected alongside an editable actor, or rolls an attack from the standalone Character Vault with Advantage selected
- **THEN** the 2014 sheet retains 2014 identity UI (`race`, `alignment`, `inspiration`) and renders populated `subclass`, `Add to Character` applies to the displayed fallback editable actor, and the standalone vault roll uses `2d20kh1`

### Requirement: Select target character via inline dropdown in the Compendium Browser
In both `Installed Packs` and `Campaign Snapshots` previews, whenever an entry is applicable to characters and at least one writable target exists, the Compendium Browser SHALL render a fused split button labeled `Add to <target>` with a dropdown arrow extension on its far right, defaulting to the selected editable character. Choosing a target SHALL apply entries to it without closing the browser or altering background selection, keeping the choice while browsing until reset or invalidated.

#### Scenario: Switching campaign target characters inside the Compendium Browser
- **WHEN** a GM or multi-character player opens the Compendium Browser with `Kestrel` selected, opens the dropdown arrow extension on `Add to Kestrel` to choose `Rowan`, and clicks `Add to Rowan` on both an installed pack item and a campaign snapshot entry
- **THEN** both entries apply to `Rowan` (syncing snapshots and notifications as normal), `Kestrel` remains unchanged and stays selected behind the modal, and the split button remains `Add to Rowan` while switching entries and tabs

#### Scenario: Respecting permissions, actor labels, and non-applicable entries
- **WHEN** a remote player opens the Compendium Browser alongside actors owned by others, or a GM views NPCs, monsters, duplicate-named actors, non-applicable entries, or a stale deleted target
- **THEN** remote players see only actors they own, GMs see all campaign actors with non-PC kind tags (`(NPC)`, `(Monster)`) and duplicate-name disambiguation (`#{id}`), non-applicable categories and zero-target states hide the split button and arrow extension, and deleted or non-editable targets fall back to the default writable actor

#### Scenario: Selecting compatible Character Vault targets outside an open campaign
- **WHEN** a user browses outside an open campaign with multiple Character Vault characters (`Aria` for `dnd5e`, `Bram` for `dnd5e`, and `Tamsin` for `pathfinder`) and previews a `dnd5e` entry
- **THEN** the dropdown arrow menu lists only compatible `dnd5e` vault characters (`Aria` and `Bram`), defaults to `Add to Aria`, and switching to `Bram` updates the button to `Add to Bram` and applies the entry directly to `Bram` without exiting the browser

### Requirement: Surface Co-GM role indicators, Host grant/revoke controls, and delegated workspace UI
The UI SHALL display a `CO-GM` HUD pill and `Co-GM` peer badge, provide Host-only `Promote`/`Revoke` controls for live peers and offline saved Co-GMs, and unlock delegated GM workspace controls while keeping hosting, `Main Menu`, role management, and D&D Beyond campaign link Host-only. Live revocation SHALL close open GM popups and clear GM selections.

#### Scenario: Host promotes and revokes live and offline Co-GMs with Host-only boundaries
- **WHEN** the Host views `Lobby Peers` with a connected player and an offline saved Co-GM entry, promotes the connected player, and the Co-GM opens the campaign HUD
- **THEN** the Co-GM sees the `CO-GM` HUD pill, `Co-GM` badge, and delegated Scenes, Maps, Tokens, Characters (all actors, ownership, delete, draft conflicts), Initiative, GM Opposition, and Compendium controls, while `Host Lobby`/`Stop`/`Copy ID`, `Promote`/`Revoke`, `Main Menu`, and D&D Beyond campaign link controls remain hidden on the Co-GM client

#### Scenario: Live revocation cleans up open GM UI immediately
- **WHEN** the Host revokes a connected Co-GM while that peer has the Maps popup, Scenes popup, selected map placement, or Compendium target edit open
- **THEN** the revoked peer immediately closes open GM popups, clears map placement selection and pending draft conflicts, switches its HUD badge back to `PLAYER`, and shows a notification explaining the role change

### Requirement: Display a compact selected-token canvas overlay
When a GM or Co-GM selects tokens with no placed map selected, the shell SHALL render a compact overlay (`hud_selected_token_menu`) reusing the selected-map overlay position, clear of other HUD overlays with scroll clamping, and omit duplicate cards from the Play tab. Single selection SHALL show full token controls with `Done` and `Open Sheet`; multi-selection SHALL show only `Done`, visibility summary, and toggles. Regular players SHALL NOT see it.

#### Scenario: Editing a single token and opening its linked character sheet from the canvas overlay
- **WHEN** the GM selects a single token on the active scene while the right drawer is closed (or showing the `Play` tab), edits its properties, toggles visibility, or clicks `Open Sheet` on a linked actor token
- **THEN** the floating canvas overlay—not the `Play` tab sidepanel—shows a truncated label header with `Done`, actor-synced `Label` (disabled when linked), `World`/`Zone`-bounded `Size`, duplicate-safe `Actor` link selector, linked HP/Temp HP quick controls with `Open Sheet`, color swatches, `Set Image`/`Clear`, `Visibility` toggle, and `Delete Token`; edits persist and sync immediately, and `Open Sheet` opens the right drawer directly to that actor on `Characters`

#### Scenario: Managing visibility for multi-selected tokens and dismissing via Done
- **WHEN** the GM selects two or more tokens via `Area` marquee selection, clicks `Hide from Players` or `Show to Players`, and then clicks `Done`
- **THEN** the floating overlay displays only the `Selected Tokens (2)` header with `Done`, visibility summary, and visibility toggle actions (omitting `Label`, `Size`, `Actor`, `Set Image`, `Damage`, `Heal`, and `Delete Token`), toggling updates all selected tokens' visibility, and `Done` clears the selection and hides the overlay

#### Scenario: Shared overlay position, non-overlapping layout, and role gating across viewport sizes
- **WHEN** either a placed map or a token is selected across narrow and wide viewports with the dice & session log bar collapsed or expanded, or when viewed by a Host GM, promoted Co-GM, or regular remote player
- **THEN** `hud_selected_token_menu` occupies the exact same floating slot and width as `hud_selected_map_menu` (staying clear of the top-left HUD bar, top-right HUD bar, dice & session log bar, and bottom tool bar with scroll clamping above the bottom bar), suppresses itself when a map placement is selected, displays for Host GMs and Co-GMs, and stays hidden for regular remote players and after live Co-GM revocation

### Requirement: Run native sign-in WebView and OS data paths reliably on Windows 11 and Linux
On Windows 11 and Linux, the opt-in sign-in subprocess SHALL store transient browser data in a per-session temporary directory deleted on exit, work on both Wayland and X11 on Linux, poll cookies after authentication popups, and fall back to URL-scoped cookie queries. Windows release builds SHALL hide console windows, and OS data, cache, and compendium paths SHALL ignore empty environment variables while preserving existing macOS paths.

#### Scenario: Launching from a read-only Windows installation without a console window
- **WHEN** a user runs the Windows release binary installed in a read-only directory and triggers opt-in third-party sign-in
- **THEN** neither the main window nor the sign-in subprocess flashes a console window, the subprocess writes transient WebView data only to a temporary folder cleaned up on exit, cookie capture reads the session token cleanly without printing secrets, and empty `LOCALAPPDATA` falls back to `APPDATA`, `USERPROFILE\AppData\Local`, or temp storage

#### Scenario: Running sign-in and resolving OS directories on Linux Wayland and X11
- **WHEN** a user launches the application on Linux under Wayland or X11 and resolves local data, cache, and compendium directories with empty or set XDG environment variables
- **THEN** the sign-in subprocess embeds its WebView inside a GTK container compatible with both Wayland and X11, cleans up transient WebView data on exit, and resolves data and compendium directories under `$XDG_DATA_HOME/rpg-atelier` (or `~/.local/share/rpg-atelier`) and cache under `$XDG_CACHE_HOME/rpg-atelier/assets` (or `~/.cache/rpg-atelier/assets`)

### Requirement: Package cross-platform release archives and native installers via manual workflows
The repository SHALL provide per-OS packaging scripts and strictly `workflow_dispatch`-only CI and release workflows for macOS ARM, Windows 11, and Linux. CI SHALL enforce zero warnings and verify tests across default and `--no-default-features` builds, while release packaging SHALL emit portable archives, native installers (Windows NSIS `.exe`, Linux `.AppImage`, macOS `.dmg`), and `SHA256SUMS.txt` alongside a documented cross-platform smoke checklist.

#### Scenario: Running manual CI verification across macOS, Windows, and Linux
- **WHEN** a maintainer triggers the CI workflow manually via `workflow_dispatch`
- **THEN** the matrix runs on `ubuntu-latest`, `windows-latest`, and `macos-latest` with all required Linux desktop and D-Bus packages installed, enforces zero warnings, runs workspace tests, and verifies both default features and `--no-default-features` builds without running on push, pull request, or tag events

#### Scenario: Generating cross-platform release installers, portable archives, and checksums
- **WHEN** a maintainer triggers the release workflow manually via `workflow_dispatch` (or runs the OS packaging script locally)
- **THEN** the build produces the platform's release portable archive and native installer (`.zip` and NSIS `.exe` on Windows, `.tar.gz` and `.AppImage` on Linux, `.app` `.tar.gz` and `.dmg` on macOS ARM) plus `SHA256SUMS.txt` without printing secrets or bundling WebView runtimes into the main VTT window

### Requirement: Collapse Characters sidebar selector and creator into a compact toolbar
When at least one character is visible in the `Characters` sidebar, the desktop shell SHALL anchor only a single compact top toolbar containing the active character selector button, a `+` create/import button, and Compendium/Packs quick actions above the sheet scroll area. Character filtering, search, entity selection, and character creation/vault import SHALL open in dismissible popups, while empty campaigns (`0` visible characters) SHALL display inline create/import controls.

#### Scenario: Switching, filtering, and searching characters from the selector popup
- **WHEN** a user opens the `Characters` sidebar with one or more visible characters, clicks the active character selector button, uses inline GM kind filter chips or `Search entities...`, and selects an entity from the vertical list
- **THEN** the popup displays filter chips, focused search input, and a straight vertical list, clicking an entity switches selection and closes the popup, and the anchored top bar remains a single compact row without pinning the list above the sheet

#### Scenario: Creating or importing a character from the compact toolbar and empty-campaign state
- **WHEN** a user clicks `+` to create a character or import a compatible Vault character, opens the sidebar with zero visible characters, or narrows the drawer to `280 px`
- **THEN** submitting inside the `+` popup creates or imports the character and closes the popup, empty campaigns render Create and compatible Vault Import controls inline until the first character exists, and narrow drawers condense Compendium and Packs to icon buttons with tooltips so the selector label never clips behind them

### Requirement: Publish and verify Ed25519-signed release update manifests
The release workflow SHALL generate and upload an Ed25519-signed `latest.json` manifest and detached `latest.json.sig` covering all five update targets (`macos-aarch64`, `windows-x86_64-installer`, `windows-x86_64-portable`, `linux-x86_64-appimage`, `linux-x86_64-portable`). Clients SHALL verify HTTPS origin, detached Ed25519 signature, strict SemVer upgrade order, and asset SHA-256 digest before applying any download.

#### Scenario: Generating and verifying a valid signed release manifest
- **WHEN** a release is published with `RELEASE_SIGNING_KEY` configured and a client checks `latest.json` and `latest.json.sig` whose version exceeds the running binary
- **THEN** the client accepts the manifest signature against its embedded public key, resolves the matching platform entry, downloads the archive or installer over HTTPS from the allowed release host, verifies its exact byte size and SHA-256 digest, and marks it ready to apply

#### Scenario: Rejecting tampered, downgraded, or off-origin update artifacts
- **WHEN** `latest.json.sig` fails Ed25519 verification, the manifest version is equal to or older than the running version, an asset URL uses HTTP or an unapproved host/path, or the downloaded file fails SHA-256 verification
- **THEN** the client rejects the update immediately, deletes any partial `.part` file, never executes or replaces the installed binary, and displays a clear error message in the Launcher

### Requirement: Provide Launcher-only one-click self-update with per-OS atomic apply and safe fallback
The desktop shell SHALL check for updates asynchronously only on the Launcher, placing update controls inside `General Settings -> Updates` rather than a permanently anchored Launcher bar. When an update is available, downloading, or requires manual fallback on the Launcher, a subtle clickable notification indicator SHALL appear beside the gear button to open `Updates`. Active campaigns and lobbies SHALL hide that indicator and never download, restart, or auto-apply updates in-session.

#### Scenario: Checking, skipping, downloading, and cancelling updates from the Launcher
- **WHEN** the user starts on the Launcher with auto-check enabled, opens `General Settings -> Updates` (directly or via the subtle update notification indicator beside the gear button), clicks `Check for Updates`, clicks `Skip`, or starts and cancels a download while no campaign or lobby is active
- **THEN** no permanently anchored update bar appears across Launcher menus, the notification indicator shows only when an update is available, downloading, or requires manual fallback, skipping persists across restarts for that version without suppressing newer versions, cancelling removes temporary `.part` data, and active campaigns or hosted lobbies hide the notification indicator and disable update download/apply controls

#### Scenario: Applying a verified update atomically across macOS ARM, Windows 11, and Linux
- **WHEN** the user clicks `Update & Restart` inside `General Settings -> Updates` on a writable installed build after download verification succeeds
- **THEN** macOS ARM replaces `RPG Atelier.app` from the verified `.tar.gz` via a detached helper with rollback protection and relaunches without quarantine flags, Windows 11 runs `-setup.exe /S /RELAUNCH` for NSIS installs or swaps `.exe.old` for portable `.zip` installs (cleaning `.old` on next startup), and Linux atomically replaces `$APPIMAGE` or the portable executable and relaunches

#### Scenario: Falling back safely on development builds or read-only install directories
- **WHEN** the running binary resides under a development `target/` directory or a non-writable installation folder (such as `Program Files` or a read-only `/Applications`)
- **THEN** the updater skips in-place binary replacement and offers a button inside `General Settings -> Updates` to reveal/open the verified installer or release page in the browser instead of failing with a permission error

### Requirement: Provide General Settings modal with persisted appearance and control preferences
The desktop shell SHALL provide a compact gear icon button on the Launcher and in the active tabletop HUD that opens a dismissible `General Settings` modal. The modal SHALL let users switch curated theme presets, accent color presets, and canvas input mode (`Auto`, `Trackpad`, `Mouse`) with immediate visual updates and reset-to-defaults, persisting all settings in `DATA_DIR/settings.json` (migrating legacy `update_prefs.json` and falling back cleanly on corrupt JSON).

#### Scenario: Opening General Settings and switching theme, accent, and input mode
- **WHEN** a user clicks the gear icon button on the Launcher or tabletop HUD and selects a different theme preset, accent color preset, or canvas input mode
- **THEN** the `General Settings` modal opens with `Appearance`, `Controls`, and `Updates` sections, the UI repaints immediately with the selected palette and input mode, clicking `Reset Defaults` restores `Dark Atelier`, `Brass`, and `Auto`, and pressing `Escape` or `Close` dismisses the modal

#### Scenario: Persisting preferences and migrating legacy update_prefs.json
- **WHEN** the application starts with an existing `DATA_DIR/update_prefs.json` and no `DATA_DIR/settings.json`, or with a corrupt `settings.json`
- **THEN** legacy `auto_check_updates` and `skipped_version` values migrate cleanly into the loaded settings, corrupt JSON falls back to defaults without blocking startup, and subsequent changes save atomically to `DATA_DIR/settings.json`

### Requirement: Collapse Launcher campaign creation and lobby join forms behind saved-list headers
When saved campaigns exist, the `GM` Launcher SHALL hide `Campaign Workspace` behind a `Saved Campaigns` header `+` button opening a dismissible modal, rendering it inline when empty. When saved lobbies exist, the `Player / Co-GM` Launcher SHALL hide `Join P2P Session` behind a `Saved Lobbies` header `+` button opening a dismissible modal, rendering it inline when empty. In-flight joins SHALL show an inline `Cancel` banner regardless of modal state.

#### Scenario: GM creates or opens a campaign from the Saved Campaigns header modal and falls back inline when empty
- **WHEN** a user opens the `GM` Launcher with one or more saved campaigns, clicks the `+` (`New Campaign`) button in the `Saved Campaigns` header to open the modal, selects a system or module option, creates a campaign or opens a custom path, or removes the last saved campaign
- **THEN** `Campaign Workspace` is not pinned alongside `Saved Campaigns` while saved entries exist, the modal accepts system/module dropdown selections without dismissing prematurely, valid create or open actions close the modal and start the campaign flow (while validation errors keep the modal open with feedback), pressing `Escape` or clicking outside/`Close` dismisses the modal, and removing the last saved campaign restores `Campaign Workspace` inline

#### Scenario: Player joins a lobby from the Saved Lobbies header modal, cancels in-flight join, and falls back inline when empty
- **WHEN** a user opens the `Player / Co-GM` Launcher with one or more saved lobbies, clicks the `+` (`Join Lobby`) button in the `Saved Lobbies` header to open the modal, submits a Lobby ID or initiates a join from a saved lobby card, or removes the last saved lobby
- **THEN** `Join P2P Session` is not pinned above `Saved Lobbies` while saved entries exist, submitting a valid join closes the modal and displays an inline `Joining lobby...` banner with a `Cancel` button that aborts the connection attempt regardless of modal state, pressing `Escape` or clicking outside/`Close` dismisses the modal, and removing the last saved lobby restores `Join P2P Session` inline

### Requirement: Render Offline Sheet drafts with the unified Character Vault sheet interface
The Launcher `Offline Sheet` editor SHALL render cached campaign characters with the same unified header, two-column responsive layout, checks and rolls, actions, spellcasting, rests, defenses, inventory, passive bonuses, and currency controls as the Character Vault, while keeping `Back`, `Character`, draft status, and `Discard Draft`. Opening the Compendium Browser during offline editing SHALL target compatible offline draft characters.

#### Scenario: Editing, rolling, resting, and discarding in the unified Offline Sheet UI
- **WHEN** a disconnected player opens `Offline Sheet` on a Saved Lobby, edits sheet fields, spends a spell slot or use, executes an action, triggers a check roll, takes a rest, or clicks `Discard Draft`
- **THEN** the editor displays the unified header (without duplicate raw identity or spellcasting pack sections on D&D 5e), uses a two-column layout on wide viewports, persists edits and action/rest mutations as a dirty offline draft with live status feedback, and `Discard Draft` reverts the draft to base state and refreshes cached derived values immediately

#### Scenario: Applying a Compendium Browser entry to an open Offline Sheet draft
- **WHEN** a player opens `Browser` from the Launcher top bar while editing an Offline Sheet and clicks `Add to <Name>` on a compatible entry
- **THEN** the target selector lists compatible owned offline characters from that lobby defaulting to the active character, applies the entry directly to that offline draft, marks it dirty, and refreshes the rendered sheet immediately

### Requirement: Provide a Main Menu D&D Beyond Account Manager and per-role account switcher
When D&D Beyond auth is enabled, the Main Menu top bar SHALL include a `D&D Beyond` button beside Settings gear (without changing bar height) opening a dimmed, scrollable Account Manager modal (`Order::Foreground`). In-role cards, Profile Manager, Import modal, and active sessions SHALL offer an account switcher, scope-only `Disconnect`, and `+ Add Account`.

#### Scenario: Managing saved accounts from the Main Menu top bar without shifting layout
- **WHEN** a user opens the Main Menu Launcher, clicks `D&D Beyond` beside the Settings gear, adds or renames an account, and inspects which roles/profiles use it
- **THEN** the Main Menu top bar keeps the exact same height as the role header bar, the Account Manager modal dims the background and scrolls cleanly, displays `Used by:` references for GM and local profiles alongside `Verify`, `Rename`, `Sign Out & Remove`, and `+ Add Account` (with collapsed cookie-paste fallback and macOS passkey hint), and closes on `Escape`, `Close`, or outside click without closing prematurely during nested popups

#### Scenario: Selecting and switching signed-in accounts inside roles, modals, and active sessions
- **WHEN** a user opens the D&D Beyond Account card or modal inside GM mode, Player/Co-GM mode, the Profile Manager modal, the D&D Beyond Import modal, or an active tabletop session
- **THEN** the user can select any already signed-in account from a dropdown (without dropdown occlusion or accidental modal dismissal), switch between accounts on the fly, disconnect only the current role/profile without signing out other scopes, or sign in a new account auto-bound to that role/profile

### Requirement: Display read-only keybinds reference in General Settings
The `General Settings` modal SHALL include a read-only `Keybinds` tab grouping canvas navigation, map ping, and tool editing shortcuts using OS-appropriate key labels (`Option`, `Cmd`, `Delete`, and `Return` on macOS; `Alt`, `Ctrl`, `Delete / Backspace`, and `Enter` on Windows and Linux). Inline canvas hints SHALL match the host OS labels.

#### Scenario: Viewing OS-aware read-only keybinds inside General Settings
- **WHEN** a user opens `General Settings` and selects the `Keybinds` tab on macOS, Windows, or Linux
- **THEN** the modal displays read-only grouped shortcuts with OS-appropriate labels (`Shift + Option + Click` / `Cmd + Scroll / Pinch` on macOS; `Shift + Alt + Click` / `Ctrl + Scroll / Pinch` on Windows and Linux) without offering inline remapping
