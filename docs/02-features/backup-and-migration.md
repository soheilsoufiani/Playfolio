# Feature Spec — Encrypted Backup & JSON Migration

> **Source:** [srs.md](../../srs.md) §4.12 (`FR-B01..FR-B05`), §4.13 (`FR-X01..FR-X02`), §12 (`D-01`, `D-03`).

---

## 1. Encrypted Backup & Restore (`FR-B01..FR-B05`)

| ID | Pri | Requirement |
|---|---|---|
| **FR-B01** | M | Pack full local DB (`playfolio.db` — safely checkpointed/snapshotted via SQLite backup API so WAL state is consistent) and non-secret `settings` into an uncompressed `.tar` archive, then encrypt into **one file** using standard `age` passphrase encryption (`scrypt` KDF, compatible with official `age` CLI tools). Including referenced local cover and avatar files (`covers/` + avatar) SHALL be user-selectable via a checkbox in the **Create Backup** dialog, **OFF (unchecked) by default** (preserving the 6-toggle Settings cap in `FR-S01` / `D-02`). |
| **FR-B02** | M | Destination in v1: **local file only** (user picks path via save file dialog). Cloud backup destinations deferred post-v1 (`D-01`). |
| **FR-B03** | M | Restore takes backup file + passphrase, decrypts and unpacks it, validates archive/DB integrity, and replaces `playfolio.db` + non-secret `settings` under `%LOCALAPPDATA%\Playfolio\` (routed through the single-writer SQLite pipeline, keeping a **safety copy** of the current DB aside, restorable automatically on failure). **Restore variants:** (a) **With media:** also restores bundled `covers/` and avatar files under `%LOCALAPPDATA%\Playfolio\`; (b) **DB + settings only (default):** leaves existing local media untouched, and any `cover_path` / `avatar_path` missing on disk falls back cleanly to UI placeholders and is skipped safely without error during static-site export (users can manually re-pick or auto-fetch covers later). Wrong passphrase SHALL fail with plain-language error (`"Wrong passphrase — your current data was not touched"`, `NF-U03`) and SHALL NOT corrupt or touch current DB. |
| **FR-B04** | M | Published website is NOT the backup mechanism; UI SHALL state that progress survives device change via the encrypted backup file. |
| **FR-B05** | M | README and UI SHALL warn clearly that a **lost passphrase means a lost backup** (no recovery path by design, passphrase never stored). |

### Backup Exclusion Guardrail (`FR-S03`, `NF-S06`)
- API secrets (Cloudflare API token, SteamGridDB API key) live in Windows Credential Manager and SHALL NOT be included in backups.

---

## 2. Unencrypted JSON Data Export / Import (`FR-X01..FR-X02`)

| ID | Pri | Requirement |
|---|---|---|
| **FR-X01** | M | Export full library + sessions + profile + non-secret settings to a documented JSON file, and import it back, for migration without the encrypted backup. Unencrypted export SHALL display a clear warning and SHALL **omit all API tokens/keys**. |
| **FR-X02** | M | Every entity (`games`, `sessions`, `profile`) SHALL use a stable **GUID** (`TEXT` UUID). Never use auto-increment integer IDs as cross-device identity. |
