fn cfg_bool(sheet, key) {
    if !("_config" in sheet) {
        return false;
    }
    let c = sheet["_config"];
    key in c && c[key] == true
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
        "" + sheet[key]
    } else {
        fallback
    }
}

fn max2(a, b) {
    if a >= b { a } else { b }
}

fn min2(a, b) {
    if a <= b { a } else { b }
}

fn prof_rank_bonus(rank, level, pwl) {
    let base = switch rank {
        "trained" => 2,
        "expert" => 4,
        "master" => 6,
        "legendary" => 8,
        _ => 0,
    };
    if base == 0 {
        if pwl { -2 } else { 0 }
    } else if pwl {
        base
    } else {
        level + base
    }
}

fn abp_attack(lv) {
    if lv >= 16 { 3 } else if lv >= 10 { 2 } else if lv >= 2 { 1 } else { 0 }
}

fn abp_damage_dice(lv) {
    if lv >= 19 { 4 } else if lv >= 12 { 3 } else if lv >= 4 { 2 } else { 1 }
}

fn abp_defense(lv) {
    if lv >= 18 { 3 } else if lv >= 11 { 2 } else if lv >= 5 { 1 } else { 0 }
}

fn abp_perception(lv) {
    if lv >= 19 { 3 } else if lv >= 13 { 2 } else if lv >= 7 { 1 } else { 0 }
}

fn abp_save(lv) {
    if lv >= 20 { 3 } else if lv >= 14 { 2 } else if lv >= 8 { 1 } else { 0 }
}

fn abp_skill(lv) {
    if lv >= 17 { 3 } else if lv >= 9 { 2 } else if lv >= 3 { 1 } else { 0 }
}

fn read_conditions(sheet) {
    if !cfg_bool(sheet, "conditions_enabled") {
        return #{
            frightened: 0,
            sickened: 0,
            clumsy: 0,
            enfeebled: 0,
            drained: 0,
            stupefied: 0,
            off_guard: false,
            status_bonus: 0,
            status_penalty: 0,
            circ_bonus: 0,
            circ_penalty: 0,
        };
    }
    #{
        frightened: get_int(sheet, "frightened", 0),
        sickened: get_int(sheet, "sickened", 0),
        clumsy: get_int(sheet, "clumsy", 0),
        enfeebled: get_int(sheet, "enfeebled", 0),
        drained: get_int(sheet, "drained", 0),
        stupefied: get_int(sheet, "stupefied", 0),
        off_guard: get_bool(sheet, "off_guard"),
        status_bonus: get_int(sheet, "status_bonus", 0),
        status_penalty: get_int(sheet, "status_penalty", 0),
        circ_bonus: get_int(sheet, "circumstance_bonus", 0),
        circ_penalty: get_int(sheet, "circumstance_penalty", 0),
    }
}

fn status_pen_for_attr(cond, attr) {
    let base = max2(max2(cond.frightened, cond.sickened), cond.status_penalty);
    let extra = switch attr {
        "str" => cond.enfeebled,
        "dex" => cond.clumsy,
        "con" => cond.drained,
        "int" => cond.stupefied,
        "wis" => cond.stupefied,
        "cha" => cond.stupefied,
        _ => 0,
    };
    max2(base, extra)
}

fn sit_mod(cond, attr) {
    cond.status_bonus - status_pen_for_attr(cond, attr) + cond.circ_bonus - cond.circ_penalty
}

fn attr_value(mods, key) {
    switch key {
        "str" => mods.str_m,
        "dex" => mods.dex_m,
        "con" => mods.con_m,
        "int" => mods.int_m,
        "wis" => mods.wis_m,
        "cha" => mods.cha_m,
        _ => 0,
    }
}

fn build_conditions_text(cond, shield_raised) {
    let items = [];
    if cond.frightened > 0 { items.push("Frightened " + cond.frightened); }
    if cond.sickened > 0 { items.push("Sickened " + cond.sickened); }
    if cond.clumsy > 0 { items.push("Clumsy " + cond.clumsy); }
    if cond.enfeebled > 0 { items.push("Enfeebled " + cond.enfeebled); }
    if cond.drained > 0 { items.push("Drained " + cond.drained); }
    if cond.stupefied > 0 { items.push("Stupefied " + cond.stupefied); }
    if cond.off_guard { items.push("Off-Guard"); }
    if shield_raised { items.push("Shield Raised"); }
    if cond.status_bonus > 0 { items.push("+" + cond.status_bonus + " Status"); }
    if cond.circ_bonus > 0 { items.push("+" + cond.circ_bonus + " Circ"); }
    if items.len() == 0 {
        "None"
    } else {
        let out = "";
        let i = 0;
        while i < items.len() {
            if i > 0 { out += ", "; }
            out += items[i];
            i += 1;
        }
        out
    }
}

fn format_damage_formula(dice_cnt, die_sides, bonus) {
    let expr = "" + dice_cnt + "d" + die_sides;
    if bonus > 0 {
        expr + "+" + bonus
    } else if bonus < 0 {
        expr + bonus
    } else {
        expr
    }
}

fn compute_derived(sheet) {
    let lv = get_int(sheet, "level", 1);
    let pwl = cfg_bool(sheet, "proficiency_without_level");
    let abp = cfg_bool(sheet, "abp");
    let cond = read_conditions(sheet);

    let mods = #{
        str_m: get_int(sheet, "str", 0),
        dex_m: get_int(sheet, "dex", 0),
        con_m: get_int(sheet, "con", 0),
        int_m: get_int(sheet, "int", 0),
        wis_m: get_int(sheet, "wis", 0),
        cha_m: get_int(sheet, "cha", 0),
    };

    let base_max_hp = get_int(sheet, "max_hp", 15);
    let eff_max_hp = max2(1, base_max_hp - cond.drained * lv);
    let dying = get_int(sheet, "dying", 0);
    let doomed = get_int(sheet, "doomed", 0);
    let recovery_dc = 10 + dying;
    let dying_threshold = max2(1, 4 - doomed);

    let key_attr = get_str(sheet, "key_attribute", "str");
    let class_prof = prof_rank_bonus(get_str(sheet, "prof_class_dc", "trained"), lv, pwl);
    let class_dc = 10 + attr_value(mods, key_attr) + class_prof + sit_mod(cond, key_attr);

    let armor_prof = prof_rank_bonus(get_str(sheet, "prof_armor", "trained"), lv, pwl);
    let dex_cap = get_int(sheet, "armor_dex_cap", 5);
    let eff_dex = min2(mods.dex_m, dex_cap);
    let armor_item = get_int(sheet, "armor_item_bonus", 0) + (if abp { abp_defense(lv) } else { 0 });
    let shield_raised = get_bool(sheet, "shield_raised");
    let shield_b = if shield_raised { get_int(sheet, "shield_bonus", 2) } else { 0 };
    let ac_circ_bonus = max2(cond.circ_bonus, shield_b);
    let ac_circ_pen = max2(cond.circ_penalty, if cond.off_guard { 2 } else { 0 });
    let ac_val = 10 + eff_dex + armor_prof + armor_item + cond.status_bonus - status_pen_for_attr(cond, "dex") + ac_circ_bonus - ac_circ_pen;

    let perc_prof = prof_rank_bonus(get_str(sheet, "prof_perception", "trained"), lv, pwl);
    let perc_item = if abp { abp_perception(lv) } else { get_int(sheet, "perception_item_bonus", 0) };
    let perception_bonus = mods.wis_m + perc_prof + perc_item + sit_mod(cond, "wis");
    let perception_dc = 10 + perception_bonus;

    let save_item = if abp { abp_save(lv) } else { get_int(sheet, "save_item_bonus", 0) };
    let save_fort_bonus = mods.con_m + prof_rank_bonus(get_str(sheet, "prof_fortitude", "trained"), lv, pwl) + save_item + sit_mod(cond, "con");
    let save_ref_bonus = mods.dex_m + prof_rank_bonus(get_str(sheet, "prof_reflex", "trained"), lv, pwl) + save_item + sit_mod(cond, "dex");
    let save_will_bonus = mods.wis_m + prof_rank_bonus(get_str(sheet, "prof_will", "trained"), lv, pwl) + save_item + sit_mod(cond, "wis");

    let melee_attr = if get_bool(sheet, "melee_finesse") { "dex" } else { "str" };
    let melee_item = if abp { abp_attack(lv) } else { get_int(sheet, "melee_item_bonus", 0) };
    let melee_attack_bonus = attr_value(mods, melee_attr) + prof_rank_bonus(get_str(sheet, "prof_melee", "trained"), lv, pwl) + melee_item + sit_mod(cond, melee_attr);
    let melee_dice = if abp { max2(get_int(sheet, "melee_damage_dice", 1), abp_damage_dice(lv)) } else { get_int(sheet, "melee_damage_dice", 1) };
    let melee_die = get_int(sheet, "melee_damage_die", 8);
    let melee_dmg_mod = get_int(sheet, "melee_damage_bonus", 0) + mods.str_m - cond.enfeebled;
    let melee_damage_summary = format_damage_formula(melee_dice, melee_die, melee_dmg_mod);

    let ranged_item = if abp { abp_attack(lv) } else { get_int(sheet, "ranged_item_bonus", 0) };
    let ranged_attack_bonus = mods.dex_m + prof_rank_bonus(get_str(sheet, "prof_ranged", "trained"), lv, pwl) + ranged_item + sit_mod(cond, "dex");
    let ranged_dice = if abp { max2(get_int(sheet, "ranged_damage_dice", 1), abp_damage_dice(lv)) } else { get_int(sheet, "ranged_damage_dice", 1) };
    let ranged_die = get_int(sheet, "ranged_damage_die", 6);
    let prop_str = if get_bool(sheet, "ranged_propulsive") {
        if mods.str_m > 0 { (mods.str_m / 2) - cond.enfeebled } else { mods.str_m - cond.enfeebled }
    } else {
        0
    };
    let ranged_dmg_mod = get_int(sheet, "ranged_damage_bonus", 0) + prop_str;
    let ranged_damage_summary = format_damage_formula(ranged_dice, ranged_die, ranged_dmg_mod);

    let armor_pen = get_int(sheet, "armor_check_penalty", 0);
    let skill_item = if abp { abp_skill(lv) } else { get_int(sheet, "skill_item_bonus", 0) };
    let acrobatics_bonus = mods.dex_m + prof_rank_bonus(get_str(sheet, "prof_acrobatics", "untrained"), lv, pwl) + skill_item + armor_pen + sit_mod(cond, "dex");
    let arcana_bonus = mods.int_m + prof_rank_bonus(get_str(sheet, "prof_arcana", "untrained"), lv, pwl) + skill_item + sit_mod(cond, "int");
    let athletics_bonus = mods.str_m + prof_rank_bonus(get_str(sheet, "prof_athletics", "untrained"), lv, pwl) + skill_item + armor_pen + sit_mod(cond, "str");
    let crafting_bonus = mods.int_m + prof_rank_bonus(get_str(sheet, "prof_crafting", "untrained"), lv, pwl) + skill_item + sit_mod(cond, "int");
    let deception_bonus = mods.cha_m + prof_rank_bonus(get_str(sheet, "prof_deception", "untrained"), lv, pwl) + skill_item + sit_mod(cond, "cha");
    let diplomacy_bonus = mods.cha_m + prof_rank_bonus(get_str(sheet, "prof_diplomacy", "untrained"), lv, pwl) + skill_item + sit_mod(cond, "cha");
    let intimidation_bonus = mods.cha_m + prof_rank_bonus(get_str(sheet, "prof_intimidation", "untrained"), lv, pwl) + skill_item + sit_mod(cond, "cha");
    let medicine_bonus = mods.wis_m + prof_rank_bonus(get_str(sheet, "prof_medicine", "untrained"), lv, pwl) + skill_item + sit_mod(cond, "wis");
    let nature_bonus = mods.wis_m + prof_rank_bonus(get_str(sheet, "prof_nature", "untrained"), lv, pwl) + skill_item + sit_mod(cond, "wis");
    let occultism_bonus = mods.int_m + prof_rank_bonus(get_str(sheet, "prof_occultism", "untrained"), lv, pwl) + skill_item + sit_mod(cond, "int");
    let performance_bonus = mods.cha_m + prof_rank_bonus(get_str(sheet, "prof_performance", "untrained"), lv, pwl) + skill_item + sit_mod(cond, "cha");
    let religion_bonus = mods.wis_m + prof_rank_bonus(get_str(sheet, "prof_religion", "untrained"), lv, pwl) + skill_item + sit_mod(cond, "wis");
    let society_bonus = mods.int_m + prof_rank_bonus(get_str(sheet, "prof_society", "untrained"), lv, pwl) + skill_item + sit_mod(cond, "int");
    let stealth_bonus = mods.dex_m + prof_rank_bonus(get_str(sheet, "prof_stealth", "untrained"), lv, pwl) + skill_item + armor_pen + sit_mod(cond, "dex");
    let survival_bonus = mods.wis_m + prof_rank_bonus(get_str(sheet, "prof_survival", "untrained"), lv, pwl) + skill_item + sit_mod(cond, "wis");
    let thievery_bonus = mods.dex_m + prof_rank_bonus(get_str(sheet, "prof_thievery", "untrained"), lv, pwl) + skill_item + armor_pen + sit_mod(cond, "dex");
    let lore_bonus = mods.int_m + prof_rank_bonus(get_str(sheet, "prof_lore", "untrained"), lv, pwl) + skill_item + sit_mod(cond, "int");

    let sp_attr = get_str(sheet, "spell_key_attr", "int");
    let sp_prof = prof_rank_bonus(get_str(sheet, "prof_spell", "trained"), lv, pwl);
    let sp_item = if abp { abp_attack(lv) } else { get_int(sheet, "spell_item_bonus", 0) };
    let spell_attack_bonus = attr_value(mods, sp_attr) + sp_prof + sp_item + sit_mod(cond, sp_attr);
    let spell_dc = 10 + attr_value(mods, sp_attr) + sp_prof + sit_mod(cond, sp_attr);

    #{
        effective_max_hp: eff_max_hp,
        recovery_dc: recovery_dc,
        dying_threshold: dying_threshold,
        str_mod: mods.str_m,
        dex_mod: mods.dex_m,
        con_mod: mods.con_m,
        int_mod: mods.int_m,
        wis_mod: mods.wis_m,
        cha_mod: mods.cha_m,
        class_dc: class_dc,
        ac: ac_val,
        ac_total: ac_val,
        perception_bonus: perception_bonus,
        perception_dc: perception_dc,
        save_fort_bonus: save_fort_bonus,
        save_ref_bonus: save_ref_bonus,
        save_will_bonus: save_will_bonus,
        melee_attack_bonus: melee_attack_bonus,
        melee_damage_summary: melee_damage_summary,
        ranged_attack_bonus: ranged_attack_bonus,
        ranged_damage_summary: ranged_damage_summary,
        acrobatics_bonus: acrobatics_bonus,
        arcana_bonus: arcana_bonus,
        athletics_bonus: athletics_bonus,
        crafting_bonus: crafting_bonus,
        deception_bonus: deception_bonus,
        diplomacy_bonus: diplomacy_bonus,
        intimidation_bonus: intimidation_bonus,
        medicine_bonus: medicine_bonus,
        nature_bonus: nature_bonus,
        occultism_bonus: occultism_bonus,
        performance_bonus: performance_bonus,
        religion_bonus: religion_bonus,
        society_bonus: society_bonus,
        stealth_bonus: stealth_bonus,
        survival_bonus: survival_bonus,
        thievery_bonus: thievery_bonus,
        lore_bonus: lore_bonus,
        spell_attack_bonus: spell_attack_bonus,
        spell_dc: spell_dc,
        conditions_summary: build_conditions_text(cond, shield_raised),
    }
}

fn level_based_dc(level, pwl) {
    let table = [14, 15, 16, 18, 19, 20, 22, 23, 24, 26, 27, 28, 30, 31, 32, 34, 35, 36, 38, 39, 40, 42, 44, 46, 48, 50];
    let clamped = if level < 0 { 0 } else if level >= table.len() { table.len() - 1 } else { level };
    let dc = table[clamped];
    if pwl {
        let adjusted = dc - clamped;
        if adjusted < 1 { 1 } else { adjusted }
    } else {
        dc
    }
}

fn simple_dc(tier, pwl) {
    if pwl {
        switch tier {
            "untrained" => 10,
            "trained" => 15,
            "expert" => 20,
            "master" => 25,
            "legendary" => 30,
            _ => 10,
        }
    } else {
        switch tier {
            "untrained" => 10,
            "trained" => 15,
            "expert" => 20,
            "master" => 30,
            "legendary" => 40,
            _ => 10,
        }
    }
}

fn format_signed_term(d20_term, bonus) {
    if bonus > 0 {
        d20_term + "+" + bonus
    } else if bonus < 0 {
        d20_term + bonus
    } else {
        d20_term
    }
}

fn format_d20_check(bonus, mode, target) {
    let d20_term = switch mode {
        "fortune" => "2d20kh1",
        "misfortune" => "2d20kl1",
        _ => "1d20",
    };
    let expr = format_signed_term(d20_term, bonus);
    if target > 0 {
        "pool(" + expr + ";target=" + target + ";tie_wins;degree_step=10;nat_shift)"
    } else {
        expr
    }
}

fn resolve_map_penalty(sheet, mode, agile) {
    let stage = if mode == "map2" {
        1
    } else if mode == "map3" {
        2
    } else {
        let s = get_str(sheet, "map_stage", "0");
        if s == "1" { 1 } else if s == "2" { 2 } else { 0 }
    };
    let step = if agile { 4 } else { 5 };
    -(stage * step)
}

fn build_roll(sheet, action_id, mode) {
    let pwl = cfg_bool(sheet, "proficiency_without_level");
    let gm_adj = get_int(sheet, "gm_dc_adjustment", 0);
    if action_id == "gm_dc_by_level" {
        let dc = level_based_dc(get_int(sheet, "gm_dc_level", 1), pwl) + gm_adj;
        return "" + max2(1, dc);
    }
    if action_id.starts_with("gm_dc_simple_") {
        let tier = action_id.sub_string(13);
        let dc = simple_dc(tier, pwl) + gm_adj;
        return "" + max2(1, dc);
    }

    let d = compute_derived(sheet);
    if action_id == "damage_melee" {
        return d.melee_damage_summary;
    }
    if action_id == "damage_ranged" {
        return d.ranged_damage_summary;
    }

    let queued_target = get_int(sheet, "_target", 0);
    let sheet_target = get_int(sheet, "target_dc", 0);
    let target = if queued_target > 0 { queued_target } else { sheet_target };

    if action_id == "recovery_check" {
        let dying = get_int(sheet, "dying", 0);
        let rec_dc = 10 + (if dying > 0 { dying } else { 1 });
        return format_d20_check(0, mode, rec_dc);
    }
    if action_id == "flat_check" {
        return format_d20_check(0, mode, target);
    }

    if action_id == "strike_melee" {
        let map_pen = resolve_map_penalty(sheet, mode, get_bool(sheet, "melee_agile"));
        return format_d20_check(d.melee_attack_bonus + map_pen, mode, target);
    }
    if action_id == "strike_ranged" {
        let map_pen = resolve_map_penalty(sheet, mode, get_bool(sheet, "ranged_agile"));
        return format_d20_check(d.ranged_attack_bonus + map_pen, mode, target);
    }
    if action_id == "spell_attack" {
        let map_pen = resolve_map_penalty(sheet, mode, false);
        return format_d20_check(d.spell_attack_bonus + map_pen, mode, target);
    }
    if action_id == "skill_athletics" && (mode == "map2" || mode == "map3") {
        let map_pen = resolve_map_penalty(sheet, mode, false);
        return format_d20_check(d.athletics_bonus + map_pen, mode, target);
    }

    let actions = #{
        initiative: d.perception_bonus,
        initiative_stealth: d.stealth_bonus,
        perception: d.perception_bonus,
        save_fortitude: d.save_fort_bonus,
        save_reflex: d.save_ref_bonus,
        save_will: d.save_will_bonus,
        skill_acrobatics: d.acrobatics_bonus,
        skill_arcana: d.arcana_bonus,
        skill_athletics: d.athletics_bonus,
        skill_crafting: d.crafting_bonus,
        skill_deception: d.deception_bonus,
        skill_diplomacy: d.diplomacy_bonus,
        skill_intimidation: d.intimidation_bonus,
        skill_medicine: d.medicine_bonus,
        skill_nature: d.nature_bonus,
        skill_occultism: d.occultism_bonus,
        skill_performance: d.performance_bonus,
        skill_religion: d.religion_bonus,
        skill_society: d.society_bonus,
        skill_stealth: d.stealth_bonus,
        skill_survival: d.survival_bonus,
        skill_thievery: d.thievery_bonus,
        skill_lore: d.lore_bonus,
    };

    if !(action_id in actions) {
        throw "unknown roll action: " + action_id;
    }

    format_d20_check(actions[action_id], mode, target)
}
