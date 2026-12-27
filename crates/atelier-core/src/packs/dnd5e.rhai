fn edition(sheet) {
    if !("_config" in sheet) {
        return "2014";
    }
    let c = sheet["_config"];
    if "edition" in c && c["edition"] == "2024" {
        return "2024";
    }
    "2014"
}

fn get_int(sheet, key, fallback) {
    if key in sheet && sheet[key] != () {
        let v = sheet[key];
        if type_of(v) == "i64" {
            return v;
        }
    }
    fallback
}

fn get_bool(sheet, key) {
    key in sheet && sheet[key] == true
}

fn get_str(sheet, key, fallback) {
    if key in sheet && sheet[key] != () {
        return "" + sheet[key];
    }
    fallback
}

fn clamp_int(v, lo, hi) {
    if v < lo {
        return lo;
    }
    if v > hi {
        return hi;
    }
    v
}

fn max2(a, b) {
    if a >= b { a } else { b }
}

fn ability_mod(score) {
    let diff = score - 10;
    if diff >= 0 {
        return diff / 2;
    }
    (diff - 1) / 2
}

fn prof_bonus(sheet) {
    let lv = get_int(sheet, "level", 1);
    if lv < 1 {
        return 2;
    }
    2 + ((lv - 1) / 4)
}

fn item_is_active(item) {
    if type_of(item) != "map" {
        return false;
    }
    let qty = get_int(item, "quantity", 1);
    if qty <= 0 {
        return false;
    }
    if !get_bool(item, "equipped") {
        return false;
    }
    if get_bool(item, "requires_attunement") && !get_bool(item, "attuned") {
        return false;
    }
    true
}

fn eff_ability_score(base_score, add_bonus, set_floor) {
    let total = base_score + add_bonus;
    if set_floor > 0 {
        return max2(total, set_floor);
    }
    total
}

fn skill_bonus(sheet, mod_val, prof_key, exp_key, prof, joat, d20_pen) {
    let prof_add = 0;
    if get_bool(sheet, exp_key) {
        prof_add = prof * 2;
    } else if get_bool(sheet, prof_key) {
        prof_add = prof;
    } else if joat {
        prof_add = prof / 2;
    }
    mod_val + prof_add + d20_pen
}

fn save_bonus(sheet, mod_val, prof_key, prof, misc, d20_pen) {
    let prof_add = if get_bool(sheet, prof_key) { prof } else { 0 };
    mod_val + prof_add + misc + d20_pen
}

fn check_bonus(mod_val, prof, joat, d20_pen) {
    let joat_add = if joat { prof / 2 } else { 0 };
    mod_val + joat_add + d20_pen
}

fn format_dice_bonus(dice_count, die_sides, bonus) {
    let base = dice_count + "d" + die_sides;
    if bonus > 0 {
        return base + "+" + bonus;
    }
    if bonus < 0 {
        return base + bonus;
    }
    base
}

fn calc_effective_speed(ed, ex, base_speed) {
    if ed == "2014" {
        if ex >= 5 {
            return 0;
        }
        if ex >= 2 {
            return base_speed / 2;
        }
        return base_speed;
    }
    if ex >= 6 {
        return 0;
    }
    max2(0, base_speed - 5 * ex)
}

fn calc_effective_max_hp(ed, ex, base_max_hp) {
    if ed == "2014" && ex >= 4 {
        return max2(1, base_max_hp / 2);
    }
    base_max_hp
}

fn format_mastery_summary(mastery, melee_mod, mastery_dc) {
    let mod_pos = if melee_mod > 0 { melee_mod } else { 0 };
    if mastery == "cleave" { return "Cleave (Extra Target)"; }
    if mastery == "graze" { return "Graze (On Miss +" + mod_pos + ")"; }
    if mastery == "nick" { return "Nick (Light Extra Attack)"; }
    if mastery == "push" { return "Push (10 ft)"; }
    if mastery == "sap" { return "Sap (Target Disadv)"; }
    if mastery == "slow" { return "Slow (-10 ft Speed)"; }
    if mastery == "topple" { return "Topple (CON DC " + mastery_dc + ")"; }
    if mastery == "vex" { return "Vex (Adv Next Attack)"; }
    "None"
}

fn build_status_summary(sheet, ed, ex, eff_max_hp) {
    let tags = [];
    if ex == 6 {
        tags.push("Exhaustion Lv6 (Lethal)");
    } else if ex > 0 {
        let exh_tag = "Exh Lv" + ex;
        if ed == "2024" {
            let pen = 2 * ex;
            let sp = 5 * ex;
            exh_tag += " (-" + pen + " D20";
            exh_tag += ", -" + sp + "ft)";
        }
        tags.push(exh_tag);
    }
    let hp_now = max2(0, get_int(sheet, "hp", 10));
    if hp_now <= eff_max_hp / 2 {
        tags.push("Bloodied");
    }
    if get_bool(sheet, "concentrating") {
        tags.push("Concentrating");
    }
    if get_bool(sheet, "surprised") {
        if ed == "2024" {
            tags.push("Surprised (Init Disadv)");
        } else {
            tags.push("Surprised");
        }
    }
    if tags.len() == 0 {
        return "Normal";
    }
    let joined = "";
    for t in tags {
        if joined != "" {
            joined += " | ";
        }
        joined += t;
    }
    joined
}

fn format_slot_part(prefix, rem, max_val) {
    let s = prefix;
    s += " ";
    s += rem;
    s += "/";
    s += max_val;
    s
}

fn build_spell_slots_summary(sheet) {
    let joined = "";
    for lvl in 1..=9 {
        let max_key = "spell_slot_";
        max_key += lvl;
        max_key += "_max";
        let max_val = max2(0, get_int(sheet, max_key, 0));
        if max_val > 0 {
            let used_key = "spell_slot_";
            used_key += lvl;
            used_key += "_used";
            let used_val = clamp_int(get_int(sheet, used_key, 0), 0, max_val);
            let rem = max_val - used_val;
            let prefix = "L";
            prefix += lvl;
            if joined != "" {
                joined += " | ";
            }
            joined += format_slot_part(prefix, rem, max_val);
        }
    }
    let pact_max = max2(0, get_int(sheet, "pact_slot_max", 0));
    if pact_max > 0 {
        let pact_lv = clamp_int(get_int(sheet, "pact_slot_level", 1), 1, 5);
        let pact_used = clamp_int(get_int(sheet, "pact_slot_used", 0), 0, pact_max);
        let pact_rem = pact_max - pact_used;
        let prefix = "Pact (L";
        prefix += pact_lv;
        prefix += ")";
        if joined != "" {
            joined += " | ";
        }
        joined += format_slot_part(prefix, pact_rem, pact_max);
    }
    if joined == "" {
        return "None";
    }
    joined
}

fn compute_derived(sheet) {
    let ed = edition(sheet);
    let ed_label = if ed == "2024" { "D&D 5.5e (2024)" } else { "D&D 5e (2014)" };
    let prof = prof_bonus(sheet);
    let ex = clamp_int(get_int(sheet, "exhaustion", 0), 0, 6);
    let d20_pen = if ed == "2024" { -2 * ex } else { 0 };
    let joat = get_bool(sheet, "jack_of_all_trades");

    let item_ac = 0;
    let item_saves = 0;
    let item_spell_atk = 0;
    let item_spell_dc = 0;
    let item_add_str = 0;
    let item_add_dex = 0;
    let item_add_con = 0;
    let item_add_int = 0;
    let item_add_wis = 0;
    let item_add_cha = 0;
    let item_set_str = 0;
    let item_set_dex = 0;
    let item_set_con = 0;
    let item_set_int = 0;
    let item_set_wis = 0;
    let item_set_cha = 0;

    if "sheet_inventory" in sheet && type_of(sheet["sheet_inventory"]) == "array" {
        for item in sheet["sheet_inventory"] {
            if !("bonuses" in item) || type_of(item["bonuses"]) != "map" {
                continue;
            }
            if !item_is_active(item) {
                continue;
            }
            let b = item["bonuses"];
            item_ac += get_int(b, "ac", 0);
            item_saves += get_int(b, "saving_throws", 0);
            item_spell_atk += get_int(b, "spell_attack", 0);
            item_spell_dc += get_int(b, "spell_save_dc", 0);
            item_add_str += get_int(b, "str", 0);
            item_add_dex += get_int(b, "dex", 0);
            item_add_con += get_int(b, "con", 0);
            item_add_int += get_int(b, "int", 0);
            item_add_wis += get_int(b, "wis", 0);
            item_add_cha += get_int(b, "cha", 0);
            item_set_str = max2(item_set_str, get_int(b, "str_set", 0));
            item_set_dex = max2(item_set_dex, get_int(b, "dex_set", 0));
            item_set_con = max2(item_set_con, get_int(b, "con_set", 0));
            item_set_int = max2(item_set_int, get_int(b, "int_set", 0));
            item_set_wis = max2(item_set_wis, get_int(b, "wis_set", 0));
            item_set_cha = max2(item_set_cha, get_int(b, "cha_set", 0));
        }
    }

    let save_misc = get_int(sheet, "save_misc_bonus", 0) + item_saves;

    let str_mod = ability_mod(eff_ability_score(get_int(sheet, "str", 10), item_add_str, item_set_str));
    let dex_mod = ability_mod(eff_ability_score(get_int(sheet, "dex", 10), item_add_dex, item_set_dex));
    let con_mod = ability_mod(eff_ability_score(get_int(sheet, "con", 10), item_add_con, item_set_con));
    let int_mod = ability_mod(eff_ability_score(get_int(sheet, "int", 10), item_add_int, item_set_int));
    let wis_mod = ability_mod(eff_ability_score(get_int(sheet, "wis", 10), item_add_wis, item_set_wis));
    let cha_mod = ability_mod(eff_ability_score(get_int(sheet, "cha", 10), item_add_cha, item_set_cha));

    let shield_add = if get_bool(sheet, "shield_equipped") {
        get_int(sheet, "shield_bonus", 2)
    } else {
        0
    };
    let effective_ac = get_int(sheet, "ac", 10) + shield_add + item_ac;

    let base_max_hp = max2(1, get_int(sheet, "max_hp", 10));
    let effective_max_hp = calc_effective_max_hp(ed, ex, base_max_hp);
    let base_speed = max2(0, get_int(sheet, "speed", 30));
    let effective_speed = calc_effective_speed(ed, ex, base_speed);

    let joat_add = if joat { prof / 2 } else { 0 };
    let init_bonus = dex_mod + joat_add + get_int(sheet, "init_misc_bonus", 0) + d20_pen;

    let perception_bonus = skill_bonus(sheet, wis_mod, "prof_perception", "exp_perception", prof, joat, d20_pen);
    let pass_pen = if ed == "2014" && ex >= 1 { 5 } else { 0 };
    let passive_perception = 10 + perception_bonus - pass_pen;

    let melee_mod = if get_bool(sheet, "melee_finesse") { max2(str_mod, dex_mod) } else { str_mod };
    let melee_prof = if !("melee_proficient" in sheet) || get_bool(sheet, "melee_proficient") { prof } else { 0 };
    let melee_magic = get_int(sheet, "melee_magic_bonus", 0);
    let melee_attack_bonus = melee_mod + melee_prof + melee_magic + d20_pen;
    let melee_damage_summary = format_dice_bonus(
        max2(1, get_int(sheet, "melee_damage_dice", 1)),
        max2(4, get_int(sheet, "melee_damage_die", 8)),
        melee_mod + melee_magic
    );

    let ranged_prof = if !("ranged_proficient" in sheet) || get_bool(sheet, "ranged_proficient") { prof } else { 0 };
    let ranged_magic = get_int(sheet, "ranged_magic_bonus", 0);
    let ranged_attack_bonus = dex_mod + ranged_prof + ranged_magic + d20_pen;
    let ranged_damage_summary = format_dice_bonus(
        max2(1, get_int(sheet, "ranged_damage_dice", 1)),
        max2(4, get_int(sheet, "ranged_damage_die", 6)),
        dex_mod + ranged_magic
    );

    let spell_attr = get_str(sheet, "spellcasting_ability", "int");
    let spell_mod = int_mod;
    if spell_attr == "wis" {
        spell_mod = wis_mod;
    } else if spell_attr == "cha" {
        spell_mod = cha_mod;
    }
    let spell_misc = get_int(sheet, "spell_misc_bonus", 0);
    let spell_attack_bonus = spell_mod + prof + spell_misc + item_spell_atk + d20_pen;
    let spell_save_dc = 8 + prof + spell_mod + spell_misc + item_spell_dc;
    let spell_slots_summary = build_spell_slots_summary(sheet);

    let mastery_dc = 8 + prof + max2(str_mod, dex_mod);
    let mastery_summary = format_mastery_summary(
        get_str(sheet, "weapon_mastery_primary", "none"),
        melee_mod,
        mastery_dc
    );
    let status_summary = build_status_summary(sheet, ed, ex, effective_max_hp);

    #{
        edition_label: ed_label,
        proficiency_bonus: prof,
        effective_ac: effective_ac,
        effective_max_hp: effective_max_hp,
        effective_speed: effective_speed,
        initiative_bonus: init_bonus,
        passive_perception: passive_perception,
        status_summary: status_summary,
        str_mod: str_mod,
        dex_mod: dex_mod,
        con_mod: con_mod,
        int_mod: int_mod,
        wis_mod: wis_mod,
        cha_mod: cha_mod,
        check_str_bonus: check_bonus(str_mod, prof, joat, d20_pen),
        check_dex_bonus: check_bonus(dex_mod, prof, joat, d20_pen),
        check_con_bonus: check_bonus(con_mod, prof, joat, d20_pen),
        check_int_bonus: check_bonus(int_mod, prof, joat, d20_pen),
        check_wis_bonus: check_bonus(wis_mod, prof, joat, d20_pen),
        check_cha_bonus: check_bonus(cha_mod, prof, joat, d20_pen),
        save_str_bonus: save_bonus(sheet, str_mod, "prof_save_str", prof, save_misc, d20_pen),
        save_dex_bonus: save_bonus(sheet, dex_mod, "prof_save_dex", prof, save_misc, d20_pen),
        save_con_bonus: save_bonus(sheet, con_mod, "prof_save_con", prof, save_misc, d20_pen),
        save_int_bonus: save_bonus(sheet, int_mod, "prof_save_int", prof, save_misc, d20_pen),
        save_wis_bonus: save_bonus(sheet, wis_mod, "prof_save_wis", prof, save_misc, d20_pen),
        save_cha_bonus: save_bonus(sheet, cha_mod, "prof_save_cha", prof, save_misc, d20_pen),
        death_save_bonus: save_misc + d20_pen,
        acrobatics_bonus: skill_bonus(sheet, dex_mod, "prof_acrobatics", "exp_acrobatics", prof, joat, d20_pen),
        animal_handling_bonus: skill_bonus(sheet, wis_mod, "prof_animal_handling", "exp_animal_handling", prof, joat, d20_pen),
        arcana_bonus: skill_bonus(sheet, int_mod, "prof_arcana", "exp_arcana", prof, joat, d20_pen),
        athletics_bonus: skill_bonus(sheet, str_mod, "prof_athletics", "exp_athletics", prof, joat, d20_pen),
        deception_bonus: skill_bonus(sheet, cha_mod, "prof_deception", "exp_deception", prof, joat, d20_pen),
        history_bonus: skill_bonus(sheet, int_mod, "prof_history", "exp_history", prof, joat, d20_pen),
        insight_bonus: skill_bonus(sheet, wis_mod, "prof_insight", "exp_insight", prof, joat, d20_pen),
        intimidation_bonus: skill_bonus(sheet, cha_mod, "prof_intimidation", "exp_intimidation", prof, joat, d20_pen),
        investigation_bonus: skill_bonus(sheet, int_mod, "prof_investigation", "exp_investigation", prof, joat, d20_pen),
        medicine_bonus: skill_bonus(sheet, wis_mod, "prof_medicine", "exp_medicine", prof, joat, d20_pen),
        nature_bonus: skill_bonus(sheet, int_mod, "prof_nature", "exp_nature", prof, joat, d20_pen),
        perception_bonus: perception_bonus,
        performance_bonus: skill_bonus(sheet, cha_mod, "prof_performance", "exp_performance", prof, joat, d20_pen),
        persuasion_bonus: skill_bonus(sheet, cha_mod, "prof_persuasion", "exp_persuasion", prof, joat, d20_pen),
        religion_bonus: skill_bonus(sheet, int_mod, "prof_religion", "exp_religion", prof, joat, d20_pen),
        sleight_of_hand_bonus: skill_bonus(sheet, dex_mod, "prof_sleight_of_hand", "exp_sleight_of_hand", prof, joat, d20_pen),
        stealth_bonus: skill_bonus(sheet, dex_mod, "prof_stealth", "exp_stealth", prof, joat, d20_pen),
        survival_bonus: skill_bonus(sheet, wis_mod, "prof_survival", "exp_survival", prof, joat, d20_pen),
        melee_attack_bonus: melee_attack_bonus,
        melee_damage_summary: melee_damage_summary,
        ranged_attack_bonus: ranged_attack_bonus,
        ranged_damage_summary: ranged_damage_summary,
        spell_attack_bonus: spell_attack_bonus,
        spell_save_dc: spell_save_dc,
        spell_slots_summary: spell_slots_summary,
        weapon_mastery_dc: mastery_dc,
        weapon_mastery_summary: mastery_summary
    }
}

fn format_d20(bonus, mode) {
    let base = "1d20";
    if mode == "advantage" {
        base = "2d20kh1";
    } else if mode == "disadvantage" {
        base = "2d20kl1";
    }

    if bonus > 0 {
        return base + "+" + bonus;
    }
    if bonus < 0 {
        return base + bonus;
    }
    base
}

fn is_save_or_attack_action(action_id) {
    action_id.starts_with("save_")
        || action_id == "death_save"
        || action_id == "melee_attack"
        || action_id == "ranged_attack"
        || action_id == "spell_attack"
}

fn resolve_d20_mode(sheet, action_id, requested_mode) {
    let ed = edition(sheet);
    let ex = clamp_int(get_int(sheet, "exhaustion", 0), 0, 6);
    let has_adv = requested_mode == "advantage";
    let has_disadv = requested_mode == "disadvantage";

    if ed == "2014" && get_bool(sheet, "inspiration") {
        has_adv = true;
    }

    if ed == "2014" && ex >= 1 {
        if is_save_or_attack_action(action_id) {
            if ex >= 3 {
                has_disadv = true;
            }
        } else {
            has_disadv = true;
        }
    }

    if ed == "2024" && action_id == "initiative" && get_bool(sheet, "surprised") {
        has_disadv = true;
    }

    if has_adv && has_disadv {
        return "normal";
    }
    if has_adv {
        return "advantage";
    }
    if has_disadv {
        return "disadvantage";
    }
    "normal"
}

fn build_roll(sheet, action_id, mode) {
    let d = compute_derived(sheet);

    if action_id == "hit_die_recovery" {
        let die_size = max2(4, get_int(sheet, "hit_die_size", 8));
        return format_dice_bonus(1, die_size, d.con_mod);
    }

    let actions = #{
        initiative: d.initiative_bonus,
        melee_attack: d.melee_attack_bonus,
        ranged_attack: d.ranged_attack_bonus,
        spell_attack: d.spell_attack_bonus,
        death_save: d.death_save_bonus,
        check_str: d.check_str_bonus,
        check_dex: d.check_dex_bonus,
        check_con: d.check_con_bonus,
        check_int: d.check_int_bonus,
        check_wis: d.check_wis_bonus,
        check_cha: d.check_cha_bonus,
        save_str: d.save_str_bonus,
        save_dex: d.save_dex_bonus,
        save_con: d.save_con_bonus,
        save_int: d.save_int_bonus,
        save_wis: d.save_wis_bonus,
        save_cha: d.save_cha_bonus,
        skill_acrobatics: d.acrobatics_bonus,
        skill_animal_handling: d.animal_handling_bonus,
        skill_arcana: d.arcana_bonus,
        skill_athletics: d.athletics_bonus,
        skill_deception: d.deception_bonus,
        skill_history: d.history_bonus,
        skill_insight: d.insight_bonus,
        skill_intimidation: d.intimidation_bonus,
        skill_investigation: d.investigation_bonus,
        skill_medicine: d.medicine_bonus,
        skill_nature: d.nature_bonus,
        skill_perception: d.perception_bonus,
        skill_performance: d.performance_bonus,
        skill_persuasion: d.persuasion_bonus,
        skill_religion: d.religion_bonus,
        skill_sleight_of_hand: d.sleight_of_hand_bonus,
        skill_stealth: d.stealth_bonus,
        skill_survival: d.survival_bonus
    };

    if !(action_id in actions) {
        throw "unknown roll action: " + action_id;
    }

    let effective_mode = resolve_d20_mode(sheet, action_id, mode);
    format_d20(actions[action_id], effective_mode)
}
