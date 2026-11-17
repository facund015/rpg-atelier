---
id: DEC-013
type: decision
status: decided
tags:
  - decision
  - system-pack
  - dnd5e
  - reference
related:
  - "[[_Decisions-MOC]]"
  - "[[DEC-008 System Pack Depth and Rollout]]"
  - "[[REQ-001 Multi-System TTRPG Support]]"
---

# DEC-013: D&D 5e SRD Rules Reference

## Choice
- **Canonical D&D 5e Source of Truth**: Use the 5e System Reference Document hosted at `https://www.dandwiki.com/wiki/5e_SRD` as the reference for all D&D 5e rules, mechanics, formulas, and character sheet fields in the `"dnd5e"` system pack.
- **Canonical Skills Reference (`https://www.dandwiki.com/wiki/5e_SRD:Skills`)**: All 18 standard 5e SRD skills and their governing ability scores are:
  - **STR (1)**: Athletics (`prof_athletics`)
  - **DEX (3)**: Acrobatics (`prof_acrobatics`), Sleight of Hand (`prof_sleight_of_hand`), Stealth (`prof_stealth`)
  - **INT (5)**: Arcana (`prof_arcana`), History (`prof_history`), Investigation (`prof_investigation`), Nature (`prof_nature`), Religion (`prof_religion`)
  - **WIS (5)**: Animal Handling (`prof_animal_handling`), Insight (`prof_insight`), Medicine (`prof_medicine`), Perception (`prof_perception`), Survival (`prof_survival`)
  - **CHA (4)**: Deception (`prof_deception`), Intimidation (`prof_intimidation`), Performance (`prof_performance`), Persuasion (`prof_persuasion`)
- **Future Sheet Scope**: Upcoming `"dnd5e"` iterations (saving throws, passive perception, speed, hit dice, death saves, expertise/half-proficiency, attacks, spellcasting, equipment, features) must derive formulas, ability mappings, and naming from `https://www.dandwiki.com/wiki/5e_SRD`.

## Rationale
- Recording a single stable SRD reference avoids ad-hoc omissions (such as partial skill lists) and ensures formulas stay consistent across `"dnd5e"` schema and Rhai updates while keeping core Rust engine structs strictly system-agnostic per [[DEC-008 System Pack Depth and Rollout]].

## Rejected
- Relying on ad-hoc subsets or mixed homebrew wikis as canonical defaults for the built-in `"dnd5e"` pack.
