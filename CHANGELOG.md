# Changelog

All notable changes to `attributes-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## Unreleased

### Added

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

- Hosts can build every public action: `from_container()` on each (sharing the provider's
  definitions and revision actor) and `PruneAttributes::new()`; the provider also binds the
  concrete `AttributesManager`.
- The `delete_with_owner` setting's docs name `HasAttributes::purge_attributes`.
