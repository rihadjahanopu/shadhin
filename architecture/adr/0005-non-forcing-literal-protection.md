# ADR-0005: Non-Forcing `#1` Literal Protection & Exact-Key Habit Learning

## Context

Aggressive phonetic autocorrection frequently replaces valid uncommon names, geminates, or intentional spellings (for example replacing `sonni` / `সন্নি` with `সনি` on `Space`), degrading user trust even when dictionary coverage is high.

## Decision

1. Keep the user's literal phonetic output protected at `#1` and in the active preedit whenever no exact dictionary match exists, unless a canonical spelling rule applies under Smart Dictionary Mode with clear dominance.
2. Disable speculative typo auto-replacement at `#1` by default (`auto_apply_typo_correction = false`), surfacing dictionary, typo, prefix, and fuzzy candidates at `#2+` so users can opt in effortlessly via `Tab`, arrows, or `Alt+1–9`.
3. Key persistent habit learning (`SmartCache`, `BNWC0003`) strictly to exact `(Banglish → বাংলা)` pairs with privacy filtering so choosing `সনি` for `soni` never bleeds into `sonni`.

## Consequences

- Users can always type rare names, dialect words, and custom terms confidently without fighting the IME.
- Smart suggestions remain one keystroke away with zero regression in Top-3 suggestion recall.
