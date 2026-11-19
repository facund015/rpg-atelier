fn cfg_str(sheet, key, fallback) {
    if !("_config" in sheet) {
        return fallback;
    }
    let c = sheet["_config"];
    if key in c && c[key] != () {
        "" + c[key]
    } else {
        fallback
    }
}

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

fn bump_group(counts, group) {
    if group == "" {
        return counts;
    }
    if group in counts {
        counts[group] += 1;
    } else {
        counts[group] = 1;
    }
    counts
}

fn die_to_step(sides) {
    switch sides {
        4 => 1,
        6 => 2,
        8 => 3,
        10 => 4,
        12 => 5,
        _ => 0,
    }
}

fn shift_die(sides, delta) {
    let ladder = [4, 6, 8, 10, 12];
    let idx = 0;
    while idx < ladder.len() && ladder[idx] < sides {
        idx += 1;
    }
    let next_idx = idx + delta;
    if next_idx < 0 {
        return 0;
    }
    if next_idx >= ladder.len() {
        return 12;
    }
    ladder[next_idx]
}

fn push_die_n(dice, sides, cnt) {
    let n = if cnt < 1 { 1 } else { cnt };
    let i = 0;
    while i < n {
        dice.push(sides);
        i += 1;
    }
    dice
}

fn push_list_item(st, item, group) {
    let active = "active" in item && item.active == true;
    let sides = get_int(item, "die", 0);
    if !active || sides < 4 {
        return st;
    }
    if group == "opposition" {
        let od = st.opp_dice;
        od.push(sides);
        st.opp_dice = od;
        return st;
    }
    if group == "complications" {
        if sides == 4 {
            let d = st.dice;
            d.push(4);
            st.dice = d;
            st.pp_gain += 1;
        } else {
            let od = st.opp_dice;
            od.push(sides);
            st.opp_dice = od;
        }
        return st;
    }
    if group == "hero_dice" {
        let ex = st.extra_terms;
        ex.push("1d" + sides);
        st.extra_terms = ex;
        st.pp_cost += 1;
        return st;
    }
    let cnt = get_int(item, "count", 1);
    if group == "resources" {
        let n = if cnt < 1 { 1 } else { cnt };
        let ex = st.extra_terms;
        ex.push("" + n + "d" + sides + "kh1");
        st.extra_terms = ex;
        st.counts = bump_group(st.counts, group);
        return st;
    }
    if group == "trait_statements" {
        st.dice = push_die_n(st.dice, sides, 3);
        st.counts = bump_group(st.counts, group);
        return st;
    }
    st.dice = push_die_n(st.dice, sides, cnt);
    if group == "roles" || group == "relationships" || group == "powers" || group == "specialties" {
        st.counts = bump_group(st.counts, group);
    }
    st
}

fn add_item_list(st, items, group) {
    if group == "gm_pools" || group == "growth_pool" || group == "session_records" || group == "talents" || group == "milestones" {
        return st;
    }
    for item in items {
        st = push_list_item(st, item, group);
    }
    st
}

fn process_die_field(st, sheet, id, group, toggle_id) {
    if !get_bool(sheet, toggle_id) {
        return st;
    }
    let sides = get_int(sheet, id, 0);
    if sides < 4 {
        return st;
    }
    let d = st.dice;
    d.push(sides);
    st.dice = d;
    if group == "stress" {
        if id == "stress_corrupted" || id == "trauma_corrupted" {
            st.corrupted_used = true;
        } else if sides == 4 {
            st.pp_gain += 1;
        } else {
            st.pp_cost += 1;
        }
    } else {
        st.counts = bump_group(st.counts, group);
    }
    st
}

fn process_distinction_choice(st, sheet, id) {
    let mode = get_str(sheet, id, "off");
    if mode == "d8" {
        let d = st.dice;
        d.push(8);
        st.dice = d;
        st.counts = bump_group(st.counts, "distinctions");
        return st;
    }
    if mode == "hinder" {
        let d = st.dice;
        d.push(4);
        st.dice = d;
        st.pp_gain += 1;
        st.counts = bump_group(st.counts, "distinctions");
        return st;
    }
    if mode == "use" {
        let die_key = id;
        die_key.replace("_pool", "_die");
        let sides = get_int(sheet, die_key, 8);
        if sides >= 4 {
            let d = st.dice;
            d.push(sides);
            st.dice = d;
            st.counts = bump_group(st.counts, "distinctions");
        }
    }
    st
}

fn process_value_choice(st, sheet, id) {
    let mode = get_str(sheet, id, "off");
    if mode != "use" && mode != "question" {
        return st;
    }
    let die_key = id;
    die_key.replace("_pool", "");
    let sides = get_int(sheet, die_key, 0);
    if sides < 4 {
        return st;
    }
    if mode == "question" {
        st.dice = push_die_n(st.dice, sides, 3);
        st.questioned = true;
    } else {
        let d = st.dice;
        d.push(sides);
        st.dice = d;
    }
    st.counts = bump_group(st.counts, "values");
    st
}

fn process_field(st, sheet, meta) {
    let id = meta.id;
    let group = meta.pool_group;
    let kind = meta.kind;
    let toggle_id = meta.pool_toggle_id;

    if id == "is_shaken" && get_bool(sheet, id) {
        st.shaken = true;
        return st;
    }
    if kind == "die" && toggle_id != "" {
        return process_die_field(st, sheet, id, group, toggle_id);
    }
    if kind == "choice" && group == "distinctions" {
        return process_distinction_choice(st, sheet, id);
    }
    if kind == "choice" && group == "values" {
        return process_value_choice(st, sheet, id);
    }
    if kind == "trait_list" && id in sheet {
        return add_item_list(st, sheet[id], group);
    }
    st
}

fn apply_highest_step_shift(dice, shift) {
    if shift == 0 || dice.len() == 0 {
        return dice;
    }
    let best_idx = 0;
    let idx = 1;
    while idx < dice.len() {
        if dice[idx] > dice[best_idx] {
            best_idx = idx;
        }
        idx += 1;
    }
    let next_die = shift_die(dice[best_idx], shift);
    if next_die >= 4 {
        dice[best_idx] = next_die;
        return dice;
    }
    let kept = [];
    let j = 0;
    while j < dice.len() {
        if j != best_idx {
            kept.push(dice[j]);
        }
        j += 1;
    }
    kept
}

fn collect_state(sheet) {
    let st = #{
        dice: [],
        opp_dice: [],
        extra_terms: [],
        pp_cost: 0,
        pp_gain: 0,
        counts: #{},
        shaken: false,
        questioned: false,
        corrupted_used: false,
        exclude_twos: false,
        free_extra_keep: 0
    };

    if "_fields" in sheet {
        for meta in sheet["_fields"] {
            st = process_field(st, sheet, meta);
        }
    }

    for k in st.counts.keys() {
        let cnt = st.counts[k];
        if cnt > 1 {
            st.pp_cost += cnt - 1;
        }
    }

    let dbl = get_int(sheet, "double_die", 0);
    if dbl >= 4 {
        let d = st.dice;
        d.push(dbl);
        st.dice = d;
    }

    let scl = get_int(sheet, "scale_die", 0);
    if scl >= 4 {
        let d = st.dice;
        d.push(scl);
        st.dice = d;
        st.free_extra_keep = 1;
    }

    let opp_s = get_int(sheet, "opp_stress_die", 0);
    if opp_s >= 4 {
        let d = st.dice;
        d.push(opp_s);
        st.dice = d;
    }

    st.exclude_twos = get_bool(sheet, "exclude_twos");

    let shift = get_int(sheet, "step_shift", 0);
    st.dice = apply_highest_step_shift(st.dice, shift);
    st
}

fn join_dice(dice) {
    let expr = "";
    let idx = 0;
    for d in dice {
        if idx > 0 {
            expr += "+";
        }
        expr += "d" + d;
        idx += 1;
    }
    expr
}

fn join_terms(terms) {
    let out = "";
    let idx = 0;
    for t in terms {
        if idx > 0 {
            out += "+";
        }
        out += t;
        idx += 1;
    }
    out
}

fn top_two_die_sum(sheet) {
    let top1 = 0;
    let top2 = 0;
    if !("_fields" in sheet) {
        return 12;
    }
    for meta in sheet["_fields"] {
        if meta.kind == "die" && meta.pool_toggle_id != "" {
            let v = get_int(sheet, meta.id, 0);
            if v >= top1 {
                top2 = top1;
                top1 = v;
            } else if v > top2 {
                top2 = v;
            }
        }
    }
    if top1 + top2 > 0 { top1 + top2 } else { 12 }
}

fn compute_life_points(sheet) {
    if "physical" in sheet {
        let f = get_int(sheet, "fight", 0);
        let fo = get_int(sheet, "focus", 0);
        let s = get_int(sheet, "survive", 0);
        if f > 0 || fo > 0 || s > 0 {
            let best = f;
            if fo > best { best = fo; }
            if s > best { best = s; }
            return get_int(sheet, "physical", 8) + best;
        }
    }
    top_two_die_sum(sheet)
}

fn compute_value_stats(sheet) {
    let steps = 0;
    let max_die = 0;
    let has_values = false;
    if !("_fields" in sheet) {
        return #{ steps: 0, max_die: 0, has_values: false };
    }
    for meta in sheet["_fields"] {
        if meta.pool_group == "values" && meta.kind == "die" {
            has_values = true;
            let v = get_int(sheet, meta.id, 0);
            steps += die_to_step(v);
            if v > max_die {
                max_die = v;
            }
        }
    }
    #{ steps: steps, max_die: max_die, has_values: has_values }
}

fn format_catalyst_status(cat_sides, vstats) {
    if cat_sides < 4 {
        return "Off (PC)";
    }
    if vstats.has_values && cat_sides > vstats.max_die {
        return "Exceeds max Value d" + vstats.max_die;
    }
    if cat_sides == 12 {
        return "d12 (Twist Ready)";
    }
    "Active d" + cat_sides
}

fn format_pool_summary(st) {
    let summary = "No dice selected";
    if st.dice.len() > 0 && st.extra_terms.len() > 0 {
        summary = "" + st.dice.len() + " dice: " + join_dice(st.dice) + " + " + join_terms(st.extra_terms);
    } else if st.dice.len() > 0 {
        summary = "" + st.dice.len() + " dice: " + join_dice(st.dice);
    } else if st.extra_terms.len() > 0 {
        summary = "extra: " + join_terms(st.extra_terms);
    }

    if st.pp_gain > 0 { summary += " | +" + st.pp_gain + " PP"; }
    if st.pp_cost > 0 { summary += " | -" + st.pp_cost + " PP"; }
    if st.shaken { summary += " | Shaken (Keep 1)"; }
    if st.questioned { summary += " | Questioned (step down + growth)"; }
    if st.corrupted_used { summary += " | Corrupted (0 PP)"; }
    if st.exclude_twos { summary += " | Exclude 1-2"; }
    if st.opp_dice.len() > 0 { summary += " | Opp: " + join_dice(st.opp_dice); }
    summary
}

fn compute_derived(sheet) {
    let st = collect_state(sheet);
    let summary = format_pool_summary(st);
    let out = #{ pool_summary: summary };
    let vstats = compute_value_stats(sheet);

    if cfg_str(sheet, "value_set", "") == "heroic6" {
        let txt = "" + vstats.steps + "/15 steps";
        if vstats.steps != 15 {
            txt += " (!)";
        }
        out["value_steps_summary"] = txt;
    }

    if cfg_bool(sheet, "use_catalyst_die") {
        let cat_sides = get_int(sheet, "catalyst_die", 0);
        out["catalyst_status"] = format_catalyst_status(cat_sides, vstats);
    }

    let harm = cfg_str(sheet, "harm_mod", "");
    if harm == "life_points_ablative" {
        out["life_points_max"] = compute_life_points(sheet);
    } else if harm == "life_points_threshold" {
        let lp_max = compute_life_points(sheet);
        let w = get_int(sheet, "lp_wounds", 0);
        let s = get_int(sheet, "lp_stun", 0);
        let status = if w > lp_max {
            "Dead"
        } else if w + s > lp_max {
            "Unconscious"
        } else {
            "Active"
        };
        out["life_points_max"] = lp_max;
        out["lp_status"] = status;
    }

    out
}

fn build_player_pool_expr(sheet, st, mode, target_override) {
    if st.dice.len() == 0 {
        throw "select at least one trait die in the sheet pool";
    }
    let add_all = cfg_bool(sheet, "add_all_dice") || mode == "keep_all";
    let no_effect = cfg_bool(sheet, "no_effect_dice") || add_all;

    let keep_part = if st.shaken {
        ";keep=1"
    } else if add_all {
        ";keep=all"
    } else {
        let base_keep = switch mode {
            "keep1" => 1,
            "keep3" => 3,
            "keep4" => 4,
            _ => 2,
        };
        ";keep=" + (base_keep + st.free_extra_keep)
    };

    let ex_part = if st.exclude_twos {
        ";exclude_max=2"
    } else {
        ";exclude=1"
    };

    let eff_part = if no_effect {
        ""
    } else if mode == "keep2_eff2" {
        ";effect=2"
    } else {
        ";effect"
    };

    let extra_part = "";
    for t in st.extra_terms {
        extra_part += ";extra=" + t;
    }

    let target = if target_override > 0 {
        target_override
    } else {
        get_int(sheet, "_target", get_int(sheet, "target_difficulty", 0))
    };
    let target_part = if target > 0 {
        let base = ";target=" + target + ";margin_step=5";
        if cfg_bool(sheet, "action_based") { base + ";tie_wins" } else { base }
    } else {
        ""
    };

    let out = "pool(";
    out += join_dice(st.dice);
    out += keep_part;
    out += ex_part;
    out += eff_part;
    out += extra_part;
    out += target_part;
    out += ")";
    out
}

fn opp_pool_expr(sheet, dice) {
    let add_all = cfg_bool(sheet, "add_all_dice");
    let no_effect = cfg_bool(sheet, "no_effect_dice") || add_all;
    let keep_part = if add_all { ";keep=all" } else { ";keep=2" };
    let eff_part = if no_effect { "" } else { ";effect" };
    let out = "pool(";
    out += join_dice(dice);
    out += keep_part;
    out += ";exclude=1";
    out += eff_part;
    out += ")";
    out
}

fn append_active_item(dice, item) {
    let active = "active" in item && item.active == true;
    let sides = get_int(item, "die", 0);
    if !active || sides < 4 {
        return dice;
    }
    let cnt = get_int(item, "count", 1);
    push_die_n(dice, sides, cnt)
}

fn collect_list_dice(sheet, field_id, opp_dice) {
    let dice = [];
    if field_id in sheet {
        for item in sheet[field_id] {
            dice = append_active_item(dice, item);
        }
    }
    for od in opp_dice {
        dice.push(od);
    }
    dice
}

fn diff_params(action_id) {
    switch action_id {
        "diff_very_easy" => [4, 3],
        "diff_easy" => [6, 7],
        "diff_challenging" => [8, 11],
        "diff_hard" => [10, 15],
        "diff_very_hard" => [12, 19],
        _ => [],
    }
}

fn build_roll(sheet, action_id, mode) {
    let st = collect_state(sheet);

    if action_id == "roll_pool" {
        return build_player_pool_expr(sheet, st, mode, 0);
    }

    let dp = diff_params(action_id);
    if dp.len() == 2 {
        if cfg_bool(sheet, "static_difficulty") {
            return build_player_pool_expr(sheet, st, mode, dp[1]);
        }
        let dice = [dp[0], dp[0]];
        for od in st.opp_dice {
            dice.push(od);
        }
        return opp_pool_expr(sheet, dice);
    }

    if action_id == "roll_doom_pool" {
        let dice = collect_list_dice(sheet, "doom_pool_dice", st.opp_dice);
        if dice.len() == 0 { throw "no active doom pool dice"; }
        return opp_pool_expr(sheet, dice);
    }

    if action_id == "roll_crisis_pool" {
        let dice = collect_list_dice(sheet, "crisis_pool_dice", st.opp_dice);
        if dice.len() == 0 { throw "no active crisis pool dice"; }
        return opp_pool_expr(sheet, dice);
    }

    if action_id == "roll_challenge_pool" {
        let dice = collect_list_dice(sheet, "challenge_pool_dice", st.opp_dice);
        if dice.len() == 0 { throw "no active challenge pool dice"; }
        return opp_pool_expr(sheet, dice);
    }

    if action_id == "roll_growth_pool" {
        let dice = collect_list_dice(sheet, "growth_pool_dice", []);
        if dice.len() < 2 { throw "select at least 2 growth pool dice"; }
        let target = get_int(sheet, "_target", get_int(sheet, "target_difficulty", 0));
        let target_part = if target > 0 { ";target=" + target } else { "" };
        return "pool(" + join_dice(dice) + ";keep=2;exclude=1" + target_part + ")";
    }

    throw "unknown roll action: " + action_id;
}
