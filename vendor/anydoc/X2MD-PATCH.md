# AnyDoc 0.2.5

Source: https://github.com/firecrawl/anydoc (crates.io release 0.2.5, MIT).
The upstream source is included to make the Rust dependency reproducible.
The Markdown renderer additionally accepts an AssetId-to-path map via
`document_to_markdown_with_assets`. Without a path it retains upstream behavior.
The original parser is unchanged. x2md owns image saving and path validation.
