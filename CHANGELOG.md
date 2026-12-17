# Changelog

All notable changes to `attributes-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## 0.2.0 - 2026-12-17

### Changed

- Builds on Laravel Rust 0.4 (`laravel-rust = "0.4"`) and the 0.2 roundly crates.
- **Breaking:** with `ulid-keys` / `ulid-actor-keys`, `HostKey` / `ActorKey` are `laravel::str::Ulid`
  (the toolkit's `LowerUlid` is gone). Keys still bind and store lower case; a key given as text is
  still read all upper or all lower case only, and a mixed-case spelling is still no key.

## 0.1.0 - 2026-12-16

### Changed

- Builds on Laravel Rust 0.3 (`laravel-rust = "0.3"`); migrations take 0.3's `Transaction`.
- With `ulid-keys` / `ulid-actor-keys`, `HostKey` / `ActorKey` are the toolkit's `LowerUlid`: `owner_id`
  and `actor_id` are bound and stored lower case, as PHP's `HasUlids` writes them, so rows the PHP twin
  wrote match on PostgreSQL and SQLite.
- `HasAttributes` now requires `SoftDeletable` (re-exported from the toolkit). A trashed owner's legacy
  row (stored before its definition became unique) no longer holds its value within a scope, as PHP's
  `with('owner')` loads no trashed owner under `SoftDeletes`.

### Fixed

- Whole-set writes for an owner model on another connection (`#[model(connection = …)]`) take its row lock in a
  transaction on that connection, held until the write commits, so the lock no longer releases at once.
- A write for an owner whose row doesn't exist (built in memory with a made-up key, or a stale copy of a deleted
  one) fails with `UnsavedOwner` instead of storing an orphan row, with or without whole-set validation.
- A unique scope on a UUID or ULID owner column (`unique_within("team_id")`, `ATTRIBUTES_UNIQUE_SCOPE`) resolves
  to the column's text (a ULID lower case, as PHP stores it) instead of failing with `UnresolvedScope`.

### Added

- UUID and ULID keys, as in PHP: owners with `uuid-keys` / `ulid-keys` (`ATTRIBUTES_KEY_TYPE`,
  `HostKey`), revision actors with `uuid-actor-keys` / `ulid-actor-keys`
  (`ATTRIBUTES_ACTOR_KEY_TYPE`, `ActorKey`), independently; `host_key_type()` / `actor_key_type()`
  name the build's types, and a mismatched variable stops the boot. CI runs the string-key builds on
  SQLite and PostgreSQL.
- `ModelRef`, `RefKey`, `async_trait` and the enums' `Helpers` are re-exported at the crate root.
- CI runs the doctests.
- `Owner::with_definitions`: an owner whose definitions depend on its own data (the PHP twin's
  per-instance `attributeDefinitions()`), as tickets' custom fields need.
- Typed attributes on any model (`HasAttributes`): string, integer, float, boolean, array and
  datetime values in the PHP twin's tables and stored format.
- Definitions with validation rules, defaults, required names, encryption at rest and unique
  values per owner type, globally or within a scope (a column or a resolver); per-model
  definitions override global ones.
- Reads, writes, `set_many`, `set_validated` (whole-set validation), `sync`, `forget`,
  `forget_except`, meta, staged writes (`AttributeWriter`) and an optional whole-set mode.
- Revision history with an actor (`by()` or a resolver), rendered by
  `AttributeRevisionResource` without type paths.
- Typed query scopes: `where_attribute`, `where_attribute_in`, `where_attribute_between`,
  `where_attribute_null`, `where_has_attribute`, `order_by_attribute` and friends.
- `AttributeAttached`, `AttributeDetached` and `AttributesSynced` events, after commit.
- `laravel attributes:list` and `laravel attributes:prune`, and `AttributesFake` for tests.

### Fixed

- `Attribute::for_owner` and the factory's `for_owner` read an owner key only in its canonical
  spelling: `"05"`, `"+5"` and `" 5"` no longer name owner 5.
- Exponent numbers read as dates the way Carbon reads them (`1e3` is `1970-01-01T00:00:04Z`), and
  compact `Ymd` / `YmdHis` digits are dates, matching the PHP twin.
- The `datetime` type rule is Laravel's `date` rule: a timestamp or exponent number (`-5.5`, `1e3`,
  an integer) fails it, as in PHP.
- `attributes()` returns an error instead of panicking outside a running application.
- Keys read from text count only in their canonical form: `attributes:list product 05` and a
  `"05"` actor key no longer name key 5.
- The provider's doc comment counts three migrations.

- Hosts can build every public action: `from_container()` on each (sharing the provider's
  definitions and revision actor) and `PruneAttributes::new()`; the provider also binds the
  concrete `AttributesManager`.
- The `delete_with_owner` setting's docs name `HasAttributes::purge_attributes`.
