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

fn add_trait(dice, sheet, toggle_key, die_key) {
    if get_bool(sheet, toggle_key) {
        let sides = get_int(sheet, die_key, 0);
        if sides >= 4 {
            dice.push("d" + sides);
        }
    }
    dice
}

fn collect_pool_dice(sheet) {
    let dice = [];
    dice = add_trait(dice, sheet, "pool_agility", "agility");
    dice = add_trait(dice, sheet, "pool_alertness", "alertness");
    dice = add_trait(dice, sheet, "pool_intelligence", "intelligence");
    dice = add_trait(dice, sheet, "pool_strength", "strength");
    dice = add_trait(dice, sheet, "pool_vitality", "vitality");
    dice = add_trait(dice, sheet, "pool_willpower", "willpower");
    dice = add_trait(dice, sheet, "pool_craft", "craft");
    dice = add_trait(dice, sheet, "pool_fight", "fight");
    dice = add_trait(dice, sheet, "pool_focus", "focus");
    dice = add_trait(dice, sheet, "pool_influence", "influence");
    dice = add_trait(dice, sheet, "pool_move", "move");
    dice = add_trait(dice, sheet, "pool_notice", "notice");
    dice = add_trait(dice, sheet, "pool_sneak", "sneak");
    dice = add_trait(dice, sheet, "pool_survive", "survive");
    dice = add_trait(dice, sheet, "pool_dist_1", "dist_1_die");
    dice = add_trait(dice, sheet, "pool_dist_2", "dist_2_die");
    dice = add_trait(dice, sheet, "pool_dist_3", "dist_3_die");
    dice = add_trait(dice, sheet, "pool_bonus_die", "bonus_die");
    dice
}

fn join_plus(dice) {
    let expr = "";
    let idx = 0;
    for d in dice {
        if idx > 0 {
            expr += "+";
        }
        expr += d;
        idx += 1;
    }
    expr
}

fn compute_derived(sheet) {
    let dice = collect_pool_dice(sheet);
    let summary = if dice.len() == 0 {
        "No dice selected"
    } else {
        "" + dice.len() + " dice: " + join_plus(dice)
    };

    #{
        pool_summary: summary
    }
}

fn build_roll(sheet, action_id, mode) {
    let keep = switch mode {
        "keep3" => "3",
        _ => "2",
    };

    if action_id == "roll_pool" {
        let dice = collect_pool_dice(sheet);
        if dice.len() == 0 {
            throw "select at least one trait die in the sheet pool";
        }
        return "pool(" + join_plus(dice) + ";keep=" + keep + ";exclude=1;effect)";
    }

    if action_id == "roll_difficulty_2d8" {
        return "pool(2d8;keep=" + keep + ";exclude=1;effect)";
    }

    if action_id == "roll_crisis_3d6" {
        return "pool(3d6;keep=" + keep + ";exclude=1;effect)";
    }

    throw "unknown roll action: " + action_id;
}
