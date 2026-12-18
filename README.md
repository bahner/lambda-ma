# lambda-ma

Lambda-ma is a small direct-DID actor world for `ma-runtime` and operator. It
publishes Scheme actor behaviours and a bootstrap YAML that builders can fork,
reshape, and extend.

The world has no identity entity. A user acts as their authenticated bare
`did:ma:` DID. Rooms store every node, including bare DIDs, in one `children`
map; agents, things, and containers use full DID-URLs as their child keys.

## Contents

```text
actors/root.ma          local trust anchor and runtime service directory
actors/room.ma          room presence, exits, presentation, and room policy
actors/passage.ma          direct DID traversal policy
actors/trigger.ma      trigger actor — per-DID counters and narration rules
actors/trigger.md       trigger actor protocol — per-DID counters and narration rules
actors/faucet.ma       faucet class and routing-host virtual-member items
kinds/                  kinds used by the generated bootstrap
scheme-actor/           Scheme layers and the Wasm actor host
Makefile                publishes sources and generates dist/lambda-ma.yaml
```

The zscheme repository owns the Operator-side `stdlib.zscheme`, `runtime.zscheme`,
`avatar.zscheme`, and `events.zscheme` libraries.
Lambda-ma owns the actor behaviours and wire contract, not duplicate client-library
sources.

The bootstrap creates `#root`, `#scheduler`, and `#concourse`, and sets root's
`start` entity prop to `#concourse`. `#root :ctx?` publishes the runtime ctx
with `runtime`, `root`, `entrance` (derived from the `start` prop), an optional
`scheduler`, and a revision. A bare DID enters a room directly with `:enter`;
the room replies with the committed DID ctx.

A client that has no room address yet sends `:enter` to `#root`, which always
replies `[:entrance, <room>]` naming the room in root's optional `start` entity
prop (a full DID-URL), or `[:deny, reason]` when it is absent or invalid. Root
never admits anyone itself.

Claimed containers support owner-controlled locks. An owner may use `:lock` or
`:unlock`; `:lock <secret>` additionally grants anyone with that secret access
to `:unlock <secret>`, until the owner replaces it with another `:lock` call.

A faucet is a thing that mints identical disposable things. Its host entity
carries a routing prefix (`attributes.routing` and a matching `prefix` prop);
minted items are virtual members addressed as
`did:ma:<runtime>#<prefix><id>` and behave as ordinary `/ma/thing/0.0.1`
children, movable with `hold`/`put`/`take` and recyclable by the faucet owner.
Owner and props live on the faucet class, not on individual items. The faucet
host's own name/nick/description are distinct from the shared item presentation
(`item-name`, `item-nick`, `item-description`, falling back to the host values).

A passage is one top-level node with known endpoints; a room references it by a
cosmetic local name in its own `exits` map. A dug passage is named separately by
each room: `dig down to "Top of a very large tree" back up` names it `down` here
and `up` in the new room, and is two-way. Without `back`, a dig is one-way:
only the source room registers the exit, so `dig down` reaches a public
destination but installs no return exit there. `dig <passage-did-url> <name>`
renames this room's local entry later and registers this room as one of the
passage's endpoints, without touching the far room. Passages use the same
`:lock <secret>`
contract as containers, addressed directly: the owner or any endpoint room may
lock it, and a traveller holding the secret presents it with
`unlock <direction> with <secret>` to open the passage (a lock is global: locked
is locked, unlocked is unlocked, for everyone). There is no owner unlock
bypass; the runtime `global_key` also opens it.

Walking a passage, `go <direction>`, sends a signed intent as `:leave` to the
room. The room attests the traveller's presence and forwards the attestation to
the passage; the passage approves one destination and sends `:enter`; the
destination commits and returns a signed commit, and the passage relays the
committed ctx to the traveller. A traveller keeps one intent in flight, so a
late answer to an abandoned movement is ignored. A passage without a house uses
the source room's attestation; a passage with a house asks it for a fresh user
ctx instead. The source room must register the passage in `exits`; the
destination needs no registration and applies its own admission policy. One
passage is one object: registering it in both endpoint rooms is what makes it
two-way, and `dig ... back <direction>` is how the source room requests that
registration. A newly dug room starts private: its owner is admitted, directly
and through the passage, while other travellers are refused until the room is
made public or given a redirect.

The normative contract is
[ma-lambda-ma-v1.md](../ma-spec/runtime/ma-lambda-ma-v1.md). Local actor APIs
and bootstrap details are in [REFERENCE.md](REFERENCE.md); operational setup is
in [HOWTO.md](HOWTO.md).

## Build

Kubo/IPFS and the Rust Wasm target are required:

```sh
rustup target add wasm32-unknown-unknown
make
make check
```

The build publishes the actor inputs with `ipfs add` and writes the generated
bootstrap to `dist/lambda-ma.yaml`. Do not commit generated `dist/` content.
