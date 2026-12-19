# Changelog

All notable changes to ObscuraBrowser are documented here.

## [Unreleased]

### Added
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
