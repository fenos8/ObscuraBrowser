# Changelog

All notable changes to ObscuraBrowser are documented here.

## [Unreleased]

### Added
- Introduced SQLite schema versioning with `PRAGMA user_version` and an initial migration for existing local profiles.
- Added regression tests for legacy database migration, schema version recording, and refusal to open a database created by a newer application version.

### Privacy
- Browser history, bookmarks, settings, and tab sessions remain local to the Windows user profile. No account or cloud synchronization is introduced.
