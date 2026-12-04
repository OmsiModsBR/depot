# Specification Quality Checklist: Unsprung mass and tyre spring in Project Depot Physics

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-03
**Feature**: [spec.md](../spec.md)

## Content Quality

- [x] No implementation details (languages, frameworks, APIs)
- [x] Focused on user value and business needs
- [x] Written for non-technical stakeholders
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [x] Scope is clearly bounded
- [x] Dependencies and assumptions identified

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [x] No implementation details leak into specification

## Notes

- As in specs 002, 004 and 007, the spec names the physics model's rules (`C-3`, `C-4`, `C-5`,
  `C-7`, `D-1` to `D-3`, `D-8`) and the scripts' variables (`Axle_Suspension`,
  `Axle_Springfactor`): they are the documented behaviour this feature changes, not code structure.
- Session 2026-12-03 settled FR-004 (derived default, no new key) and FR-006 (`[momentofintertia]`
  is the whole vehicle's); all items pass.
- Session 2026-12-04 added suspension types (FR-018..FR-023): optional per-axle type entry, air
  preload law at 11.8 cm design travel, levelling and kneeling left to the script, leaf friction,
  mixed steel share. Then FR-024: optional per-vehicle design travel entry, 11.8 cm when absent. Clarify pass (3 questions): mixed split with `achse_feder` as total rate,
  read-only design travel variable for scripts (FR-025), calculator design travel field.
- Default tyre stiffness and unsprung masses are informed guesses from the cited sources;
  `/speckit-plan` research confirms or replaces them.
- Plan 2026-12-04: research settled the tyre stiffness (1.7 / 2.3 MN/m, Magweba 2019) and replaced
  the spec's first guess; rule id is `D-10`.
- Analysis 2026-12-04 (all 9 findings applied, Zane card): FR-006 pitch/roll only, design travel limit 0.24 m, T025a loose AI, edge-case tests in T028/T034, T034a timing.
