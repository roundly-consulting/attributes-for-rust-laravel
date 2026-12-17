<!-- roundly-hero:start -->
<p align="center">
  <a href="https://roundly-consulting.com/open-source/docs/attributes-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=attributes-for-rust-laravel">
    <img src="https://raw.githubusercontent.com/roundly-consulting/attributes-for-rust-laravel/main/art/hero.png" alt="Attributes for Rust Laravel — Roundly open source" width="100%">
  </a>
</p>
<!-- roundly-hero:end -->

<!-- roundly-badges:start -->
<p align="center">
  <a href="https://crates.io/crates/attributes-for-rust-laravel"><img src="https://img.shields.io/crates/v/attributes-for-rust-laravel?style=flat-square&label=release" alt="Latest release"></a>
  <a href="https://docs.rs/attributes-for-rust-laravel"><img src="https://img.shields.io/docsrs/attributes-for-rust-laravel?style=flat-square&label=docs.rs" alt="docs.rs"></a>
  <a href="https://github.com/roundly-consulting/attributes-for-rust-laravel/actions/workflows/run-tests.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/attributes-for-rust-laravel/run-tests.yml?branch=main&style=flat-square&label=tests" alt="Tests"></a>
  <a href="https://github.com/roundly-consulting/attributes-for-rust-laravel/actions/workflows/lint.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/attributes-for-rust-laravel/lint.yml?branch=main&style=flat-square&label=lint" alt="Lint"></a>
  <a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/donate-support%20our%20open%20source-F24E29?style=flat-square&logo=stripe&logoColor=white" alt="Donate"></a>
  <a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/patreon-become%20a%20patron-F96854?style=flat-square&logo=patreon&logoColor=white" alt="Patreon"></a>
  <a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=attributes-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=flat-square&logo=bitcoin&logoColor=white" alt="Crypto"></a>
</p>
<!-- roundly-badges:end -->

# Attributes for Rust Laravel

Typed custom fields on any model for Laravel Rust: attach a rating, a SKU or a launch date to a
product without a migration per field. Definitions add validation rules, defaults, required names,
encryption at rest and unique values, and every change can land in a revision history with its
actor. The twin of `attributes-for-laravel`, sharing its tables, stored format and messages.

## Installation

Requires Rust 1.99 and Laravel Rust 0.4.

```bash
cargo add attributes-for-rust-laravel
```

The crate's `sqlite`, `postgres` and `mysql` features are for its standalone builds, tests and
docs.rs only: your app's own `laravel-rust` driver feature (`database-postgres`, `database-mysql`
or `database-sqlite`) completes the build. `ModelRef`, `RefKey`, `async_trait` and the enums'
`Helpers` are re-exported at the crate root. Owners or revision actors keyed by UUID or ULID
(`ATTRIBUTES_KEY_TYPE`, `ATTRIBUTES_ACTOR_KEY_TYPE`) enable their feature in `Cargo.toml`:

```toml
attributes-for-rust-laravel = { version = "0.2", features = ["uuid-keys", "uuid-actor-keys"] } # or "ulid-…"
```

## Usage

Register the provider with your definitions and opt a model in:

```rust
use attributes_for_rust_laravel::{
    AttributeData, AttributeDefinition, AttributeType, AttributesServiceProvider, HasAttributes, SoftDeletable,
    UniqueScope,
};
use laravel::validation::Rule;

Application::configure().with_providers(|providers| {
    providers.add(
        AttributesServiceProvider::new()
            .define(AttributeDefinition::new("rating", AttributeType::Integer).rules([Rule::min_value(1), Rule::max_value(5)]))
            .define(AttributeDefinition::new("sku", AttributeType::String).unique(UniqueScope::Global)),
    );
});

impl HasAttributes for Product {}
impl SoftDeletable for Product {} // or `const DELETED_AT` for a soft-deleted model
```

Then read, write and query attributes:

```rust
product.attach_attribute("rating", 5).await?;

let attrs = product.attrs().await?;
attrs.set_many([AttributeData::new("sku", "ABC-1"), AttributeData::new("color", "red")]).await?;

let rating = attrs.get("rating").await?.int();   // Some(5)

let rated = Product::query()
    .filter(Product::where_attribute("rating", 5).await?)
    .get()
    .await?;

// Attribute [rating] failed validation: The rating field must not be greater than 5.
let refused = product.attach_attribute("rating", 9).await;
```

<!-- roundly-docs:start -->
## Documentation

The full documentation (configuration, every feature and its API, and testing) lives on our
website: **[roundly-consulting.com/open-source/docs/attributes-for-rust-laravel](https://roundly-consulting.com/open-source/docs/attributes-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=attributes-for-rust-laravel)**

Release notes are in [CHANGELOG.md](CHANGELOG.md). To contribute, see the
[contributing guide](https://github.com/roundly-consulting/.github/blob/main/CONTRIBUTING.md).
<!-- roundly-docs:end -->

<!-- roundly-support:start -->
## Support our work

This crate is free and open source, built and maintained by
[Roundly Consulting](https://roundly-consulting.com/open-source?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=attributes-for-rust-laravel).
If it saves you time, please consider supporting our open-source work — a one-time donation, a
monthly pledge on Patreon or a crypto donation helps fund maintenance, new features and new
packages.

<a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/Donate-Support%20Roundly%20open%20source-F24E29?style=for-the-badge&logo=stripe&logoColor=white" alt="Donate to Roundly open source"></a>
<a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/Patreon-Become%20a%20patron-F96854?style=for-the-badge&logo=patreon&logoColor=white" alt="Become a patron on Patreon"></a>
<a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=attributes-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/Crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=for-the-badge&logo=bitcoin&logoColor=white" alt="Donate crypto: BTC, ETH, BNB or SOL"></a>
<!-- roundly-support:end -->

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md).
