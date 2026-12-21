use crate::dice::{parse_expression, BinOp, DiceMod, DieRoll, ExprNode, RollOutcome, UnaryOp};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DDB_EVENT_SOURCE: &str = "rpg-atelier";
pub const DDB_EVENT_TYPE_ROLL_FULFILLED: &str = "dice/roll/fulfilled";
pub const DDB_DEFAULT_SET_ID: &str = "00102";
pub const SUPPORTED_DDB_DIE_SIZES: [u32; 7] = [4, 6, 8, 10, 12, 20, 100];

/// Generates a random RFC 4122 version 4 UUID formatted in lowercase hex.
pub fn generate_uuid_v4() -> String {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DdbRollType {
    #[serde(rename = "roll")]
    Roll,
    #[serde(rename = "to hit")]
    ToHit,
    #[serde(rename = "damage")]
    Damage,
    #[serde(rename = "heal")]
    Heal,
    #[serde(rename = "spell")]
    Spell,
    #[serde(rename = "save")]
    Save,
    #[serde(rename = "check")]
    Check,
    #[serde(rename = "recharge")]
    Recharge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DdbRollKind {
    #[serde(rename = "")]
    None,
    #[serde(rename = "advantage")]
    Advantage,
    #[serde(rename = "disadvantage")]
    Disadvantage,
    #[serde(rename = "critical hit")]
    CriticalHit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "u8", try_from = "u8")]
pub enum DdbDiceOperation {
    Sum = 0,
    Min = 1,
    Max = 2,
}

impl From<DdbDiceOperation> for u8 {
    fn from(op: DdbDiceOperation) -> Self {
        op as u8
    }
}

impl TryFrom<u8> for DdbDiceOperation {
    type Error = String;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Sum),
            1 => Ok(Self::Min),
            2 => Ok(Self::Max),
            other => Err(format!("unsupported dice operation code {other}")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DdbDie {
    #[serde(rename = "dieType")]
    pub die_type: String,
    #[serde(rename = "dieValue")]
    pub die_value: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DdbDieTerm {
    pub count: u32,
    #[serde(rename = "dieType")]
    pub die_type: String,
    pub operation: DdbDiceOperation,
    pub operand: Option<u32>,
    pub dice: Vec<DdbDie>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DdbDiceNotation {
    pub set: Vec<DdbDieTerm>,
    pub constant: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DdbRollResult {
    pub values: Vec<i32>,
    pub total: i32,
    pub constant: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DdbRollEntry {
    #[serde(rename = "diceNotation")]
    pub dice_notation: DdbDiceNotation,
    #[serde(rename = "rollType")]
    pub roll_type: DdbRollType,
    #[serde(rename = "rollKind")]
    pub roll_kind: DdbRollKind,
    pub result: DdbRollResult,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DdbRollContext {
    #[serde(rename = "entityId")]
    pub entity_id: Option<String>,
    #[serde(rename = "entityType")]
    pub entity_type: Option<String>,
    pub name: Option<String>,
    #[serde(rename = "avatarUrl")]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DdbRollRequest {
    pub action: String,
    pub rolls: Vec<DdbRollEntry>,
    pub context: DdbRollContext,
    #[serde(rename = "rollId")]
    pub roll_id: String,
    #[serde(rename = "setId")]
    pub set_id: String,
}

impl DdbRollRequest {
    pub fn new(action: String, rolls: Vec<DdbRollEntry>, context: DdbRollContext) -> Self {
        Self {
            action,
            rolls,
            context,
            roll_id: generate_uuid_v4(),
            set_id: String::from(DDB_DEFAULT_SET_ID),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameLogMessageScope {
    #[serde(rename = "gameId")]
    GameId,
    #[serde(rename = "userId")]
    UserId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameLogEvent {
    pub id: String,
    #[serde(rename = "dateTime")]
    pub date_time: String,
    #[serde(rename = "gameId")]
    pub game_id: String,
    #[serde(rename = "userId")]
    pub user_id: String,
    pub source: String,
    #[serde(rename = "eventType")]
    pub event_type: String,
    pub persist: bool,
    #[serde(rename = "messageScope")]
    pub message_scope: GameLogMessageScope,
    #[serde(rename = "messageTarget")]
    pub message_target: String,
    #[serde(rename = "entityId")]
    pub entity_id: Option<String>,
    #[serde(rename = "entityType")]
    pub entity_type: Option<String>,
    #[serde(rename = "connectionId")]
    pub connection_id: Option<String>,
    pub data: DdbRollRequest,
}

impl GameLogEvent {
    pub fn dice_roll_fulfilled(
        game_id: u64,
        user_id: String,
        message_scope: GameLogMessageScope,
        entity_id: Option<u64>,
        data: DdbRollRequest,
    ) -> Self {
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let game_id_str = game_id.to_string();
        let message_target = match message_scope {
            GameLogMessageScope::GameId => game_id_str.clone(),
            GameLogMessageScope::UserId => user_id.clone(),
        };
        let (entity_id_str, entity_type) = match entity_id {
            Some(id) => (Some(id.to_string()), Some(String::from("character"))),
            None => (None, None),
        };
        Self {
            id: generate_uuid_v4(),
            date_time: now_secs.to_string(),
            game_id: game_id_str,
            user_id,
            source: String::from(DDB_EVENT_SOURCE),
            event_type: String::from(DDB_EVENT_TYPE_ROLL_FULFILLED),
            persist: true,
            message_scope,
            message_target,
            entity_id: entity_id_str,
            entity_type,
            connection_id: None,
            data,
        }
    }
}

fn contains_dice(node: &ExprNode) -> bool {
    match node {
        ExprNode::Number(_) => false,
        ExprNode::Dice { .. } => true,
        ExprNode::Unary { expr, .. } => contains_dice(expr),
        ExprNode::Binary { left, right, .. } => contains_dice(left) || contains_dice(right),
    }
}

fn is_additive_compatible(node: &ExprNode) -> bool {
    match node {
        ExprNode::Number(_) | ExprNode::Dice { .. } => true,
        ExprNode::Unary { expr, .. } => is_additive_compatible(expr),
        ExprNode::Binary { op, left, right } => match op {
            BinOp::Add | BinOp::Sub => {
                is_additive_compatible(left) && is_additive_compatible(right)
            }
            BinOp::Mul | BinOp::Div | BinOp::FloorDiv | BinOp::Mod => {
                !contains_dice(left) && !contains_dice(right)
            }
        },
    }
}

fn has_variable_count_mod(node: &ExprNode) -> bool {
    match node {
        ExprNode::Number(_) => false,
        ExprNode::Dice { mods, .. } => mods.iter().any(|m| {
            matches!(
                m,
                DiceMod::RerollOnce(_)
                    | DiceMod::RerollRecursive(_)
                    | DiceMod::ExplodeOnce(_)
                    | DiceMod::ExplodeRecursive(_)
            )
        }),
        ExprNode::Unary { expr, .. } => has_variable_count_mod(expr),
        ExprNode::Binary { left, right, .. } => {
            has_variable_count_mod(left) || has_variable_count_mod(right)
        }
    }
}

fn leftmost_node(node: &ExprNode) -> &ExprNode {
    match node {
        ExprNode::Unary { expr, .. } => leftmost_node(expr),
        ExprNode::Binary { left, .. } => leftmost_node(left),
        other => other,
    }
}

/// Infers D&D Beyond `rollKind` from explicit critical flag, roll mode, or leading d20 keep syntax.
pub fn infer_roll_kind(
    outcome: &RollOutcome,
    roll_mode_id: Option<&str>,
    is_critical: bool,
) -> DdbRollKind {
    if is_critical {
        return DdbRollKind::CriticalHit;
    }
    if let Some(mode) = roll_mode_id {
        match mode.trim().to_ascii_lowercase().as_str() {
            "advantage" => return DdbRollKind::Advantage,
            "disadvantage" => return DdbRollKind::Disadvantage,
            _ => {}
        }
    }
    if let Ok(parsed) = parse_expression(&outcome.expression) {
        if let ExprNode::Dice {
            count,
            sides: 20,
            mods,
        } = leftmost_node(&parsed.root)
        {
            if mods.len() == 1 {
                match mods[0] {
                    DiceMod::KeepHighest(1) if matches!(count, 2 | 3) => {
                        return DdbRollKind::Advantage;
                    }
                    DiceMod::KeepLowest(1) if *count == 2 => {
                        return DdbRollKind::Disadvantage;
                    }
                    _ => {}
                }
            }
        }
    }
    DdbRollKind::None
}

fn is_supported_die_size(sides: u32) -> bool {
    SUPPORTED_DDB_DIE_SIZES.contains(&sides)
}

fn to_ddb_die(sides: u32, value: i32) -> DdbDie {
    DdbDie {
        die_type: format!("d{sides}"),
        die_value: value,
    }
}

fn traverse_fixed_ast(
    node: &ExprNode,
    sign: i32,
    rolls: &[DieRoll],
    cursor: &mut usize,
    terms: &mut Vec<DdbDieTerm>,
    emitted_contribution: &mut i32,
) -> bool {
    if !contains_dice(node) {
        return true;
    }
    match node {
        ExprNode::Number(_) => true,
        ExprNode::Dice { count, sides, mods } => {
            let count_usize = *count as usize;
            let Some(end) = cursor.checked_add(count_usize) else {
                return false;
            };
            let Some(term_rolls) = rolls.get(*cursor..end) else {
                return false;
            };
            *cursor = end;

            if sign > 0 && is_supported_die_size(*sides) {
                let all_non_excluded = term_rolls.iter().all(|r| !r.excluded);
                let single_keep_op = if mods.len() == 1 && all_non_excluded {
                    match mods[0] {
                        DiceMod::KeepHighest(k) if k >= 1 && (k as usize) <= term_rolls.len() => {
                            Some((DdbDiceOperation::Max, k))
                        }
                        DiceMod::KeepLowest(k) if k >= 1 && (k as usize) <= term_rolls.len() => {
                            Some((DdbDiceOperation::Min, k))
                        }
                        _ => None,
                    }
                } else {
                    None
                };

                if let Some((operation, operand)) = single_keep_op {
                    let kept_sum: i32 = term_rolls
                        .iter()
                        .filter(|r| r.kept && !r.excluded)
                        .map(|r| r.value)
                        .sum();
                    let dice: Vec<DdbDie> = term_rolls
                        .iter()
                        .map(|r| to_ddb_die(r.sides, r.value))
                        .collect();
                    *emitted_contribution = emitted_contribution.wrapping_add(kept_sum);
                    terms.push(DdbDieTerm {
                        count: dice.len() as u32,
                        die_type: format!("d{sides}"),
                        operation,
                        operand: Some(operand),
                        dice,
                    });
                } else {
                    // Always keep `count` synchronized with the emitted dice list.
                    let kept: Vec<&DieRoll> = term_rolls
                        .iter()
                        .filter(|r| r.kept && !r.excluded)
                        .collect();
                    if !kept.is_empty() {
                        let kept_sum: i32 = kept.iter().map(|r| r.value).sum();
                        let dice: Vec<DdbDie> = kept
                            .iter()
                            .map(|r| to_ddb_die(r.sides, r.value))
                            .collect();
                        *emitted_contribution = emitted_contribution.wrapping_add(kept_sum);
                        terms.push(DdbDieTerm {
                            count: dice.len() as u32,
                            die_type: format!("d{sides}"),
                            operation: DdbDiceOperation::Sum,
                            operand: None,
                            dice,
                        });
                    }
                }
            }
            true
        }
        ExprNode::Unary { op, expr } => {
            let next_sign = match op {
                UnaryOp::Plus => sign,
                UnaryOp::Minus => -sign,
            };
            traverse_fixed_ast(expr, next_sign, rolls, cursor, terms, emitted_contribution)
        }
        ExprNode::Binary { op, left, right } => match op {
            BinOp::Add => {
                traverse_fixed_ast(left, sign, rolls, cursor, terms, emitted_contribution)
                    && traverse_fixed_ast(right, sign, rolls, cursor, terms, emitted_contribution)
            }
            BinOp::Sub => {
                traverse_fixed_ast(left, sign, rolls, cursor, terms, emitted_contribution)
                    && traverse_fixed_ast(right, -sign, rolls, cursor, terms, emitted_contribution)
            }
            BinOp::Mul | BinOp::Div | BinOp::FloorDiv | BinOp::Mod => false,
        },
    }
}

/// Converts a `RollOutcome` into D&D Beyond `diceNotation`, preserving exact roll totals and
/// guaranteeing `term.count == term.dice.len()` for every emitted term.
pub fn dice_notation_from_outcome(outcome: &RollOutcome) -> DdbDiceNotation {
    let parsed_opt = parse_expression(&outcome.expression).ok();

    if let Some(parsed) = parsed_opt.as_ref() {
        if parsed.pool.is_none()
            && outcome.extra_rolls.is_empty()
            && is_additive_compatible(&parsed.root)
            && !has_variable_count_mod(&parsed.root)
        {
            let mut cursor = 0usize;
            let mut terms = Vec::new();
            let mut emitted_contribution = 0i32;
            if traverse_fixed_ast(
                &parsed.root,
                1,
                &outcome.rolls,
                &mut cursor,
                &mut terms,
                &mut emitted_contribution,
            ) && cursor == outcome.rolls.len()
            {
                return DdbDiceNotation {
                    set: terms,
                    constant: outcome.total.wrapping_sub(emitted_contribution),
                };
            }
        }
    }

    let additive_fallback = outcome.extra_rolls.is_empty()
        && parsed_opt
            .as_ref()
            .is_none_or(|p| is_additive_compatible(&p.root));
    if !additive_fallback {
        return DdbDiceNotation {
            set: Vec::new(),
            constant: outcome.total,
        };
    }

    let mut terms: Vec<DdbDieTerm> = Vec::new();
    let mut emitted_contribution = 0i32;
    let mut current_sides: Option<u32> = None;
    let mut current_dice: Vec<DdbDie> = Vec::new();

    let flush_group = |sides_opt: &mut Option<u32>,
                       dice_buf: &mut Vec<DdbDie>,
                       out: &mut Vec<DdbDieTerm>| {
        if let Some(sides) = sides_opt.take() {
            if !dice_buf.is_empty() {
                let dice = std::mem::take(dice_buf);
                out.push(DdbDieTerm {
                    count: dice.len() as u32,
                    die_type: format!("d{sides}"),
                    operation: DdbDiceOperation::Sum,
                    operand: None,
                    dice,
                });
            }
        }
    };

    for roll in &outcome.rolls {
        if !roll.kept || roll.excluded || roll.sign <= 0 || !is_supported_die_size(roll.sides) {
            flush_group(&mut current_sides, &mut current_dice, &mut terms);
            continue;
        }
        if current_sides != Some(roll.sides) {
            flush_group(&mut current_sides, &mut current_dice, &mut terms);
            current_sides = Some(roll.sides);
        }
        emitted_contribution = emitted_contribution.wrapping_add(roll.value);
        current_dice.push(to_ddb_die(roll.sides, roll.value));
    }
    flush_group(&mut current_sides, &mut current_dice, &mut terms);

    DdbDiceNotation {
        set: terms,
        constant: outcome.total.wrapping_sub(emitted_contribution),
    }
}

pub fn roll_entry_from_outcome(
    outcome: &RollOutcome,
    roll_type: DdbRollType,
    roll_kind: DdbRollKind,
) -> DdbRollEntry {
    let dice_notation = dice_notation_from_outcome(outcome);
    let values: Vec<i32> = dice_notation
        .set
        .iter()
        .flat_map(|term| term.dice.iter().map(|d| d.die_value))
        .collect();
    let result = DdbRollResult {
        values,
        total: outcome.total,
        constant: dice_notation.constant,
    };
    DdbRollEntry {
        dice_notation,
        roll_type,
        roll_kind,
        result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::evaluate_with_rng;
    use rand::SeedableRng;

    struct LcgRng(u64);

    impl LcgRng {
        fn new(seed: u64) -> Self {
            Self(seed)
        }
    }

    impl RngCore for LcgRng {
        fn next_u32(&mut self) -> u32 {
            self.next_u64() as u32
        }

        fn next_u64(&mut self) -> u64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            self.0
        }

        fn fill_bytes(&mut self, dest: &mut [u8]) {
            for chunk in dest.chunks_mut(8) {
                let bytes = self.next_u64().to_le_bytes();
                chunk.copy_from_slice(&bytes[..chunk.len()]);
            }
        }

        fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), rand::Error> {
            self.fill_bytes(dest);
            Ok(())
        }
    }

    fn eval_seeded(expr: &str, seed: u64) -> RollOutcome {
        let mut rng = LcgRng::new(seed);
        evaluate_with_rng(expr, &mut rng).unwrap()
    }

    fn term_contribution(term: &DdbDieTerm) -> i32 {
        let mut vals: Vec<i32> = term.dice.iter().map(|d| d.die_value).collect();
        match term.operation {
            DdbDiceOperation::Sum => vals.iter().sum(),
            DdbDiceOperation::Max => {
                vals.sort_by(|a, b| b.cmp(a));
                vals.into_iter()
                    .take(term.operand.unwrap_or(1) as usize)
                    .sum()
            }
            DdbDiceOperation::Min => {
                vals.sort();
                vals.into_iter()
                    .take(term.operand.unwrap_or(1) as usize)
                    .sum()
            }
        }
    }

    fn assert_invariants(entry: &DdbRollEntry, expected_total: i32) {
        let mut sum = entry.dice_notation.constant;
        for term in &entry.dice_notation.set {
            assert_eq!(term.count as usize, term.dice.len(), "term count must match dice.len()");
            assert!(
                SUPPORTED_DDB_DIE_SIZES.contains(&term.die_type[1..].parse::<u32>().unwrap()),
                "unsupported die type {}",
                term.die_type
            );
            sum += term_contribution(term);
        }
        assert_eq!(sum, expected_total, "reconstructed total must match outcome.total");
        assert_eq!(entry.result.total, expected_total);
        assert_eq!(entry.result.constant, entry.dice_notation.constant);
        let flat_len: usize = entry.dice_notation.set.iter().map(|t| t.dice.len()).sum();
        assert_eq!(entry.result.values.len(), flat_len);
    }

    #[test]
    fn serializes_standard_advantage_disadvantage_and_critical_rolls() {
        let std_out = eval_seeded("1d20+5", 1);
        let std_entry = roll_entry_from_outcome(
            &std_out,
            DdbRollType::Check,
            infer_roll_kind(&std_out, None, false),
        );
        assert_eq!(std_entry.roll_kind, DdbRollKind::None);
        assert_eq!(std_entry.dice_notation.set.len(), 1);
        assert_eq!(std_entry.dice_notation.set[0].operation, DdbDiceOperation::Sum);
        assert_eq!(std_entry.dice_notation.set[0].operand, None);
        assert_eq!(std_entry.dice_notation.constant, 5);
        assert_invariants(&std_entry, std_out.total);

        let adv_out = eval_seeded("2d20kh1+5", 2);
        let adv_entry = roll_entry_from_outcome(
            &adv_out,
            DdbRollType::ToHit,
            infer_roll_kind(&adv_out, None, false),
        );
        assert_eq!(adv_entry.roll_kind, DdbRollKind::Advantage);
        assert_eq!(adv_entry.dice_notation.set[0].operation, DdbDiceOperation::Max);
        assert_eq!(adv_entry.dice_notation.set[0].operand, Some(1));
        assert_eq!(adv_entry.dice_notation.set[0].count, 2);
        assert_invariants(&adv_entry, adv_out.total);

        let dis_out = eval_seeded("2d20kl1+3", 3);
        let dis_entry = roll_entry_from_outcome(
            &dis_out,
            DdbRollType::Save,
            infer_roll_kind(&dis_out, None, false),
        );
        assert_eq!(dis_entry.roll_kind, DdbRollKind::Disadvantage);
        assert_eq!(dis_entry.dice_notation.set[0].operation, DdbDiceOperation::Min);
        assert_eq!(dis_entry.dice_notation.set[0].operand, Some(1));
        assert_eq!(dis_entry.dice_notation.set[0].count, 2);
        assert_invariants(&dis_entry, dis_out.total);

        let crit_out = eval_seeded("2d8+4", 4);
        let crit_entry = roll_entry_from_outcome(
            &crit_out,
            DdbRollType::Damage,
            infer_roll_kind(&crit_out, None, true),
        );
        assert_eq!(crit_entry.roll_kind, DdbRollKind::CriticalHit);
        assert_invariants(&crit_entry, crit_out.total);
    }

    #[test]
    fn preserves_count_and_total_on_filtered_reroll_unsupported_and_arithmetic_expressions() {
        let kh3 = eval_seeded("4d6kh3", 5);
        let kh3_entry = roll_entry_from_outcome(&kh3, DdbRollType::Roll, DdbRollKind::None);
        assert_eq!(kh3_entry.dice_notation.set[0].operation, DdbDiceOperation::Max);
        assert_eq!(kh3_entry.dice_notation.set[0].operand, Some(3));
        assert_eq!(kh3_entry.dice_notation.set[0].count, 4);
        assert_invariants(&kh3_entry, kh3.total);

        let dl1 = eval_seeded("4d6dl1", 6);
        let dl1_entry = roll_entry_from_outcome(&dl1, DdbRollType::Roll, DdbRollKind::None);
        assert_eq!(dl1_entry.dice_notation.set[0].operation, DdbDiceOperation::Sum);
        assert_eq!(dl1_entry.dice_notation.set[0].count, 3);
        assert_eq!(dl1_entry.dice_notation.set[0].dice.len(), 3);
        assert_invariants(&dl1_entry, dl1.total);

        let mut ro_rng = rand::rngs::StdRng::seed_from_u64(42);
        let ro = evaluate_with_rng("2d6ro1+3", &mut ro_rng).unwrap();
        let ro_entry = roll_entry_from_outcome(&ro, DdbRollType::Damage, DdbRollKind::None);
        assert_eq!(ro_entry.dice_notation.set.len(), 1);
        assert_eq!(ro_entry.dice_notation.set[0].count, 2);
        assert_invariants(&ro_entry, ro.total);

        let multi = eval_seeded("1d8+2d6+4", 7);
        let multi_entry = roll_entry_from_outcome(&multi, DdbRollType::Damage, DdbRollKind::None);
        assert_eq!(multi_entry.dice_notation.set.len(), 2);
        assert_invariants(&multi_entry, multi.total);

        let sub = eval_seeded("1d20-1d4+5", 8);
        let sub_entry = roll_entry_from_outcome(&sub, DdbRollType::Check, DdbRollKind::None);
        assert_eq!(sub_entry.dice_notation.set.len(), 1);
        assert_eq!(sub_entry.dice_notation.set[0].die_type, "d20");
        assert_invariants(&sub_entry, sub.total);

        let d3 = eval_seeded("2d3+1", 9);
        let d3_entry = roll_entry_from_outcome(&d3, DdbRollType::Damage, DdbRollKind::None);
        assert!(d3_entry.dice_notation.set.is_empty());
        assert_eq!(d3_entry.dice_notation.constant, d3.total);
        assert_invariants(&d3_entry, d3.total);

        let mul = eval_seeded("(1d6+2)*2", 10);
        let mul_entry = roll_entry_from_outcome(&mul, DdbRollType::Damage, DdbRollKind::None);
        assert!(mul_entry.dice_notation.set.is_empty());
        assert_eq!(mul_entry.dice_notation.constant, mul.total);
        assert_invariants(&mul_entry, mul.total);

        let constant = eval_seeded("7", 11);
        let const_entry = roll_entry_from_outcome(&constant, DdbRollType::Damage, DdbRollKind::None);
        assert!(const_entry.dice_notation.set.is_empty());
        assert_eq!(const_entry.dice_notation.constant, 7);
        assert_invariants(&const_entry, 7);
    }

    #[test]
    fn wire_json_matches_contract_with_explicit_nulls_and_rpg_atelier_source() {
        let out = eval_seeded("1d20+4", 12);
        let entry = roll_entry_from_outcome(&out, DdbRollType::Check, DdbRollKind::None);
        let req = DdbRollRequest::new(
            String::from("Perception"),
            vec![entry],
            DdbRollContext::default(),
        );
        let ev = GameLogEvent::dice_roll_fulfilled(
            884201,
            String::from("5501"),
            GameLogMessageScope::UserId,
            None,
            req,
        );
        let json = serde_json::to_value(&ev).unwrap();
        assert_eq!(json["source"], "rpg-atelier");
        assert_eq!(json["eventType"], "dice/roll/fulfilled");
        assert_eq!(json["gameId"], "884201");
        assert_eq!(json["userId"], "5501");
        assert_eq!(json["messageScope"], "userId");
        assert_eq!(json["messageTarget"], "5501");
        assert_eq!(json["persist"], true);
        assert!(json["entityId"].is_null());
        assert!(json["entityType"].is_null());
        assert!(json["connectionId"].is_null());
        assert!(json["data"]["context"]["avatarUrl"].is_null());
        assert_eq!(json["data"]["setId"], "00102");
        assert_eq!(json["data"]["rolls"][0]["diceNotation"]["set"][0]["operation"], 0);
        assert!(json["data"]["rolls"][0]["diceNotation"]["set"][0]["operand"].is_null());

        let id = json["id"].as_str().unwrap();
        assert_eq!(id.len(), 36);
        assert_eq!(id.as_bytes()[14], b'4');
        let roundtrip: GameLogEvent = serde_json::from_value(json).unwrap();
        assert_eq!(roundtrip, ev);
    }
}
