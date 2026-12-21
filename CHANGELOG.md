# Changelog

All notable changes to ObscuraBrowser are documented here.

## [Unreleased]

### Fixed
- Added a Windows file-access probe before opening SQLite so filesystem and ACL failures are reported with the exact database path and operating-system error instead of only SQLite error 14.
- Create a first verified SQLite backup after every successful profile initialization, including a brand-new profile, so a clean first launch does not leave the recovery screen without a backup.

### Changed
- Refined the Deep Graphite theme with warmer secondary accents, stronger surface separation, clearer borders, and more distinct hover/pressed states.
- Settings and recovery dialogs now have native close controls; restore confirmation can be dismissed with its close control or Escape. Escape also dismisses Settings.


### Added
- Added regression tests proving startup restore can replace a corrupt database while preserving its original bytes, and recreate a missing database from a verified backup.
- Added a startup recovery screen when the browser database cannot be opened. It lists only SHA-256-verified local backups, supports confirmed restore without opening the damaged database first, and offers a retry action.
- Added a Settings backup manager that creates local SQLite backups and displays each backup's timestamp, size, SHA-256 fingerprint, and verification state. The UI explicitly explains that engine profile data and downloaded files are not included.
- Added a confirmation-based restore flow for SHA-256-verified backups. It checkpoints and closes the database, stages and revalidates the backup, preserves the current database as a recovery copy, rolls back if installation validation fails, and reloads the restored bookmarks, history, downloads, and saved tabs.
- Exposed safe backup creation and inventory methods through Storage; backup rotation still removes only verified backups.
- Hardened restore against active SQLite handles by requiring a complete WAL checkpoint and removing only sidecars that can be safely closed. The pre-restore database is flushed before replacement; a failed post-install validation triggers rollback.

### Fixed
- Replaced boolean equality checks in backup-rotation tests with direct negation to satisfy Clippy.
- Matched backup verification states by reference in the settings UI to avoid moving data out of the backup inventory.
- Corrected the two remaining rustfmt line-wrapping differences reported by Windows CI in backup tests.

### Fixed
- Applied the exact rustfmt line wrapping reported by Windows CI for the SHA-256 backup implementation and its tests.

### Added
- Added SHA-256 sidecar manifests for generated SQLite backups and verification against both the checksum and SQLite quick-check.
- Added backup inventory metadata (creation timestamp, file size, checksum and verification result); corrupt and checksum-mismatched backups remain visible and are never automatically deleted.
- Initial-backup detection now validates existing SQLite files; valid legacy backups receive a checksum manifest, while corrupt files no longer block a fresh backup.
- Backup rotation now prunes only checksum-verified, SQLite-valid backups and preserves all invalid or unverifiable files.
- Corrected the backup-rotation test so its assertions distinguish generated backup filenames from similarly prefixed unrelated files.
- Applied rustfmt corrections to the backup-rotation implementation reported by Windows CI.
- Added local backup rotation with a ten-file limit; only files matching Obscura's generated backup naming format are eligible for removal.
- Replaced the backup-directory iterator loop with the idiomatic `for` form required by Clippy.
- Applied rustfmt corrections to the initial-backup implementation reported by Windows CI.
- Existing schema-v1 local profiles now receive a one-time verified SQLite backup on startup when no prior backup exists; legacy pre-migration backups are preserved.
- Fixed the integrity-check unit test to call the retained validation helper directly after removing the unused `Storage::integrity_check` wrapper.
- Added SQLite quick-check validation before database configuration or schema migration; damaged originals are not automatically replaced.
- Added consistent SQLite online backups using rusqlite's backup API.
- Existing legacy databases are backed up and the backup is integrity-checked before the initial schema migration.
- Added tests for valid integrity checks, backup content, and refusing to treat a non-SQLite file as a valid database.
- Applied the CI-reported Rust formatting corrections to the backup implementation.
- Fixed the backup unit-test module import exposed by the Windows CI compile check.
- Fixed Windows backup flushing by opening the completed temporary SQLite file with write access before `sync_all`; the prior read-only handle failed with Access is denied in CI.
- Removed unused `Storage` backup/integrity wrapper methods until backup management is connected to the application; migration-time backup and integrity validation remain in place.

### Added
- Introduced SQLite schema versioning with `PRAGMA user_version` and an initial migration for existing local profiles.
- Added regression tests for legacy database migration, schema version recording, and refusal to open a database created by a newer application version.

### Privacy
- Browser history, bookmarks, settings, and tab sessions remain local to the Windows user profile. No account or cloud synchronization is introduced.
