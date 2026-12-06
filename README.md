# xmip-core-contract-yaml

YAML (YAML Ain't Markup Language) content contract: well-formed always, holding the keys and types a layout names when a Location binds one. A technology of [xmip-core-contract](https://github.com/xmip-io/xmip-core-contract).

The layout is the one the TOML (Tom's Obvious, Minimal Language) contract
reads, written in YAML. A Stream may carry several documents: every one must be well-formed, and the first is the
one a layout is held to.

Every text is held to a budget before it is built (`budget`): the copies its
aliases make may weigh at most 100 000 nodes and scalar bytes, and it may nest
at most 64 levels, an alias's copy counted as deep as what it copies. Aliases
are counted rather than refused, because anchors and merge keys are ordinary
YAML; billion laughs is refused at the alias that crosses the budget, and deep
nesting before the parser's recursion can overflow the stack.

## The declaration

`src/declaration.rs`: `SETTINGS`, `reference`, the path of the layout
documents are held to, and `NAME`, `yaml`, the word a Validate step's
`format` names it by ([Adding a
contract](../doc/adding-a-contract.md#the-declaration)).

## Verification

The included workflow is manual-only and calls the versioned shared workflow at
`xmip-io/.github@v1`.
