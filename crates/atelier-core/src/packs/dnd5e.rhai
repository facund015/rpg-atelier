fn get_int(sheet, key, fallback) {
    if key in sheet {
        sheet[key]
    } else {
        fallback
    }
}

fn get_bool(sheet, key) {
    if key in sheet {
        sheet[key] == true
    } else {
        false
    }
}

fn ability_mod(score) {
    let diff = score - 10;
    if diff >= 0 {
        diff / 2
    } else {
        (diff - 1) / 2
    }
}

fn prof_bonus(sheet) {
    let lv = get_int(sheet, "level", 1);
    if lv < 1 {
        2
    } else {
        2 + ((lv - 1) / 4)
    }
}

fn skill_bonus(sheet, ability_key, prof_key, prof) {
    let mod_val = ability_mod(get_int(sheet, ability_key, 10));
    if get_bool(sheet, prof_key) {
        mod_val + prof
    } else {
        mod_val
    }
}

fn compute_derived(sheet) {
    let prof = prof_bonus(sheet);
    #{
        proficiency_bonus: prof,
        str_mod: ability_mod(get_int(sheet, "str", 10)),
        dex_mod: ability_mod(get_int(sheet, "dex", 10)),
        con_mod: ability_mod(get_int(sheet, "con", 10)),
        int_mod: ability_mod(get_int(sheet, "int", 10)),
        wis_mod: ability_mod(get_int(sheet, "wis", 10)),
        cha_mod: ability_mod(get_int(sheet, "cha", 10)),
        save_str_bonus: skill_bonus(sheet, "str", "prof_save_str", prof),
        save_dex_bonus: skill_bonus(sheet, "dex", "prof_save_dex", prof),
        save_con_bonus: skill_bonus(sheet, "con", "prof_save_con", prof),
        save_int_bonus: skill_bonus(sheet, "int", "prof_save_int", prof),
        save_wis_bonus: skill_bonus(sheet, "wis", "prof_save_wis", prof),
        save_cha_bonus: skill_bonus(sheet, "cha", "prof_save_cha", prof),
        acrobatics_bonus: skill_bonus(sheet, "dex", "prof_acrobatics", prof),
        animal_handling_bonus: skill_bonus(sheet, "wis", "prof_animal_handling", prof),
        arcana_bonus: skill_bonus(sheet, "int", "prof_arcana", prof),
        athletics_bonus: skill_bonus(sheet, "str", "prof_athletics", prof),
        deception_bonus: skill_bonus(sheet, "cha", "prof_deception", prof),
        history_bonus: skill_bonus(sheet, "int", "prof_history", prof),
        insight_bonus: skill_bonus(sheet, "wis", "prof_insight", prof),
        intimidation_bonus: skill_bonus(sheet, "cha", "prof_intimidation", prof),
        investigation_bonus: skill_bonus(sheet, "int", "prof_investigation", prof),
        medicine_bonus: skill_bonus(sheet, "wis", "prof_medicine", prof),
        nature_bonus: skill_bonus(sheet, "int", "prof_nature", prof),
        perception_bonus: skill_bonus(sheet, "wis", "prof_perception", prof),
        performance_bonus: skill_bonus(sheet, "cha", "prof_performance", prof),
        persuasion_bonus: skill_bonus(sheet, "cha", "prof_persuasion", prof),
        religion_bonus: skill_bonus(sheet, "int", "prof_religion", prof),
        sleight_of_hand_bonus: skill_bonus(sheet, "dex", "prof_sleight_of_hand", prof),
        stealth_bonus: skill_bonus(sheet, "dex", "prof_stealth", prof),
        survival_bonus: skill_bonus(sheet, "wis", "prof_survival", prof)
    }
}

fn format_d20(bonus, mode) {
    let base = switch mode {
        "advantage" => "2d20kh1",
        "disadvantage" => "2d20kl1",
        _ => "1d20",
    };

    if bonus > 0 {
        base + "+" + bonus
    } else if bonus < 0 {
        base + bonus
    } else {
        base
    }
}

fn build_roll(sheet, action_id, mode) {
    let d = compute_derived(sheet);
    let actions = #{
        initiative: d.dex_mod,
        check_str: d.str_mod,
        check_dex: d.dex_mod,
        check_con: d.con_mod,
        check_int: d.int_mod,
        check_wis: d.wis_mod,
        check_cha: d.cha_mod,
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

    format_d20(actions[action_id], mode)
}
