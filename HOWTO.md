# lambda-ma HOWTO

Lambda-ma is a direct-DID seed world for `ma-runtime`. A user interacts as
their own `did:ma:` identity; rooms store direct DID presence and no identity
entity is created.

## Prerequisites

Install Kubo/IPFS, a current `ma` runtime, Rust, and the Wasm target:

```sh
rustup target add wasm32-unknown-unknown
ma --help
ipfs --version
```

Kubo must be running because the build publishes actor behaviours and the
bootstrap manifest to IPFS.

## Build

From this repository:

```sh
make clean
make
make check
```

This produces `dist/lambda-ma.yaml`. Do not edit that generated file; edit
actor sources, kinds, or `lambda-ma.template.yaml`, then build again.

## Start a world

```sh
ma --bootstrap dist/lambda-ma.yaml
```

Open operator, unlock or create an identity, then discover the runtime. Obtain the
room target from root or known bootstrap state and enter it directly:

```text
@runtime#root:ctx?
@runtime#concourse:enter {name: "Visitor", nick: "Visitor"}
```

Without a known room address, enter root instead — it redirects to the room in
root's `start` entity prop (the bootstrap sets `#concourse`):

```text
@runtime#root:enter
```

Root replies `[:entrance, <room>]`, or `[:deny, reason]` when `start` is absent
or invalid; enter that room directly. The client supplies the presence ctx for
you. Set `start` with the ordinary node prop verb, for example
`@runtime#root:prop start did:ma:<runtime>#other`; ownership gates the write
like any other node.

The room's reply is the current DID ctx. Plain focused commands and direct
methods both address that confirmed room; there is no intermediate actor.

The bootstrap `#concourse` is unowned. Claim it before naming, describing, or
digging from it, because room props and `:dig` are owner-only:

```text
@runtime#concourse:claim
@runtime#concourse:prop name Concourse
@runtime#concourse:dig north
```

A room created by `dig` is automatically owned by the digger.

## Create a faucet

A faucet is a routing host for virtual member items. Give the entity a
`routing` attribute and the same string in the class `prefix` prop; the runtime
attribute is not injected into plugin config. The `/ma/faucet/0.0.1` kind
extends `/ma/thing/0.0.1`:

```yaml
entities:
  gold-faucet:
    kind: /ma/faucet/0.0.1
    attributes:
      routing: gold-
    acl: open
    init: |
      (set-init-prop! "prefix" "gold-")
      (set-init-prop! "name" "Gold faucet")
      (set-init-prop! "nick" "faucet")
      (set-init-prop! "description" "A faucet of gold coins.")
      (set-init-prop! "item-name" "Gold coin")
      (set-init-prop! "item-nick" "gold")
      (set-init-prop! "item-description" "A shiny gold coin.")
```

Claim the faucet entity if you want only its owner to mint, then mint an item.
The item is announced to the caller like a forged thing and replies with its
full virtual DID-URL:

```text
@runtime#gold-faucet:claim
@runtime#gold-faucet:mint
@runtime#gold-faucet:items?
```

Items look and behave like ordinary things: `look gold`, `hold gold`, put it in
a container, take it out again, and recycle it (faucet owner only). An item has
no per-item props or ownership; change the shared item presentation with
`item-name`, `item-nick`, or `item-description` on the faucet class (the
faucet's own `name`/`nick`/`description` stay separate). Changing them
re-announces each item ctx to its committed parent. If an item has gone missing
from its parent's `children` (for example after an interrupted transfer), ask
the faucet to repair all item handshakes; each item is re-announced or
re-proposed to its recorded parent:

```text
@runtime#gold-faucet:phone-home
@runtime#gold-faucet:items?
```

Containers prune dead local
children, so use a runtime with the routing-aware `ma_entity_exists?`
(v0.7.13 or newer).

## Lock a container

After claiming a container, its owner may lock it directly. A supplied secret
allows another authenticated DID to unlock it; calling `:lock` with a different
secret replaces the old one immediately.

```text
@runtime#bag:lock supersecret
@runtime#bag:unlock supersecret
```

## Dig a passage

`dig <direction>` creates a passage and, unless `to` names an existing room
DID-URL, a new room. The source room always names the passage `<direction>`.
`back <direction>` is the explicit two-way switch: the destination room also
names the same passage, under that word. Without `back` the dig is one-way —
only the source room registers the passage, and the destination is not asked;
a public destination still admits travellers by its own policy.

```text
dig down to "Top of a very large tree" back up
dig north to did:ma:<runtime>#library back south
dig tunnel to did:ma:<runtime>#concourse
```

The two rooms name the passage independently, so renaming one end never changes
the other. `dig <passage-did-url> <name>` replaces this room's local name for a
passage and tells the passage that this room now names it; the old local name
and the far room are left untouched. A room can use this form to join a passage
it did not create:

```text
dig did:ma:<runtime>#passage-… up
```

`exits?` shows each local name and its passage DID-URL when you need the
address. The far room keeps its own word.

Digging an existing direction again is refused and reports the passage DID so
you can rename or `fill` it. Actor DIDs are deterministic per source room and
direction, so a filled direction re-dug later reuses the same passage and room
identity.

A newly dug room starts under construction (`public: false`). Its owner may
enter it directly or by walking the passage; other travellers are refused until
the room is made public or given a redirect. With `back`, the new room is born
with the return passage already in its `exits`, so the passage is two-way
immediately; without `back`, the new room starts with no exit back.

## Lock a passage

A passage is one top-level node with known endpoint rooms; a room references it
by a cosmetic local name in its `exits` map. Its owner or any endpoint room may
lock it directly. The secret contract is the same as for containers: anyone
holding the secret may unlock the passage, and a lock is global — locked is
locked for everyone until it is unlocked again. The owner has no unlock bypass;
the `global_key` also opens it.

```text
lock mirror with supersecret
unlock mirror with supersecret
```

`unlock mirror with supersecret` opens a locked passage for everyone; a
following `go mirror` then walks through. Without the secret the passage refuses
the traversal with `[:error, {traverseId, reason}]` and sends the traveller the
`nogo` text (the `nogo_msg` prop, default `This is not the way.`). The room
broadcasts only the passage's own narration; it does not invent a refusal event.

An administrator can set `global_key: <secret>` in the runtime's `ma.yaml`. It is
daemon-local and protected from CRUD; presenting it opens any locked passage and
admits its holder to any private room.

Passage narration props use the LambdaCore names (`leave_msg`, `oleave_msg`,
`arrive_msg`, `oarrive_msg`, `nogo_msg`, `onogo_msg`); the owner or any endpoint
room sets them with `:message <slot> <text>` or `:prop <key> <text>`. The short
slot names are `leave`, `oleave`, `arrive`, `oarrive`, `nogo`, and `onogo`:

```text
prop mirror nogo_msg None shall pass!
```

## Clear out disconnected players

A browser tab that simply closes never announces a departure, so its bare DID
lingers in the room as a tombstone. A roll-call rebuilds the room's children
from whoever actually answers:

```text
@runtime#concourse:roll-call begin 10
```

Every child is asked to re-announce, and ten seconds later the runtime
scheduler ends the roll-call automatically: whoever reported is kept with the
context they just sent, and whoever stayed silent is gone. Omit the seconds to
end it yourself instead:

```text
@runtime#concourse:roll-call begin
@runtime#concourse:roll-call
@runtime#concourse:roll-call end
```

Bare `:roll-call` reports who has answered so far. Only the room's owner or its
current parent may start one. The bootstrap `#concourse` is unowned until
someone claims it, so on a fresh world the owner check fails until you run the
room's `claim` command first. If nobody answers at all the swap is skipped and
the existing children are kept, since that is far more likely to be a transport
failure than a genuinely empty room.

A roll-call only contacts the children the room already has, so it cannot
re-attach a node the room has forgotten — for example an agent whose `:start`
announcement reached the room before the room itself had loaded, or an entry
whose `:enter` was refused. Such a node keeps its cached parent and repairs the
link on its next message, so it recovers on the next scheduled or user-initiated
action. While a handshake is still waiting for the destination's `:child`, the
repair targets the pending destination instead, never the room the agent just
left.

## Profile references

- Normative contract: [ma-lambda-ma-v1.md](../ma-spec/runtime/ma-lambda-ma-v1.md)
- Shipped actor API: [REFERENCE.md](REFERENCE.md)
- Actor protocol overview: [actors/README.md](actors/README.md)