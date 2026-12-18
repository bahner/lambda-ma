# lambda-ma Reference

**Version:** 2.0.0
**Status:** Draft

This is the implementation reference for the shipped lambda-ma actors. The
normative interoperability profile is
[ma-lambda-ma-v1.md](../ma-spec/runtime/ma-lambda-ma-v1.md).

## Bootstrap

The generated bootstrap contains `#root`, `#scheduler`, and the initial
`#concourse` room. `#root` is the only parentless lambda-ma node. The bootstrap
sets root's optional `start` entity prop to `#concourse`; set it with the
ordinary node `:prop start <did-url>` verb (owner-gated when root is owned, open
while unowned).

`#root :ctx?` returns the runtime ctx:

```text
{
  runtime: "did:ma:<runtime>",
  root: "did:ma:<runtime>#root",
  entrance: "did:ma:<runtime>#concourse",
  scheduler: "did:ma:<runtime>#scheduler",   ; optional
  rev: <number>
}
```

`root` and `entrance` are full DID-URLs. `entrance` is derived from root's
`start` prop; an absent or invalid value leaves the runtime ctx unavailable, so
`:ctx?` replies `[:error, reason]`. Root is pull-only: changing a prop does not
push a fresh runtime ctx to registered actors. `scheduler` is present only when
the runtime advertises one. `rev` increases when a published value changes, so
a repeated announcement of the same ctx is accepted unchanged. The same ctx is
sent to a locally registered actor on `:register`.

The `scheduler` service reference names the runtime that *hosts* the actor. A
cross-runtime passage can leave a node's spatial runtime (`here`) naming a
room on another runtime, but scheduler registrations and the matching identity
checks still address the host runtime's `#scheduler`, because only that
scheduler can dispatch back to the entity.

## Entry and room API

There is no identity entity. The bare controlling DID is `msg.from`.

A room admits presence by direct `:enter` or by a passage approval. A direct
entry carries no traversal chain; a passage entry carries a signed approval.

| Receiver | Verb | Result |
| --- | --- | --- |
| room | `:enter <ctx>` | Direct self-entry by a present DID or actor. Commits presence when the ctx is self-sent and names this room as parent. A DID that already holds committed presence is re-admitted without a key; a private room also admits its owner directly. |
| room | `:enter <approval> [<redirect>]` | Passage entry. Verifies the passage-signed approval, exactly one proof, expiry, an optional redirect, and the room's admission policy. Commits presence, replies `[:ok, <commit>]`, reports `:did-ctx` to its house, and broadcasts its new children map. A public room admits directly; a private room admits its owner or a configured `redirect`. |
| room | `:enter {key, …}` | Direct entry with the runtime `global_key`; no traversal chain. |
| room | `:leave` | Argument-free self-departure. Idempotent. |
| room | `:leave <intent>` | Traversal request from a present traveller. Verifies the signed intent, attests the traveller's child ctx, forwards `:traverse <attestation>` to the registered passage, and replies `[:ok, "accepted"]` or `[:error, reason]`. |
| room | `:leave <approval>` | Source or location removal. Accepts only a passage in `exits`, verifies the approval and its proof against this room, removes the child, and saves. A repeat is an idempotent success. |
| room | `:narrate <text> <approval> [<redirect>]` | Passage narration. Accepted when the approval's destination, proof location, or redirect destination is this room. The traveller is excluded from the broadcast. |
| room | `:dig <direction> [to <room-or-name>] [back <direction>] [with <code>]` | Owner-only. Creates a passage and, when `to` names no DID-URL, a new room. `back` is the explicit two-way switch: the destination room also names the same passage under that word. Without `back` the dig is one-way: only this room registers the exit, and the destination is not asked. Replies `Dug <direction> to <room> with key <key>` (the passage's lock secret), then broadcasts `[:event, :dig, <digger-ctx>, <direction>]` once the passage is installed. The digger's client follows that broadcast by walking the direction. |
| room | `:dig <passage-did-url> <name>` | Owner-only. Re-binds a passage in this room's `exits` map under `<name>`, dropping that passage's previous local name, and tells the passage that this room is an endpoint. |
| room | `:exit <name> <passage-did-url>` | Binds a local (cosmetic) name to an existing passage. A far-side two-way dig sends a signed request, accepted by an unowned or public room; a private owned room admits only its owner's direct bind. Registering the same passage again replaces its local name. |
| room | `:fill <direction>` | Owner-only local fill: sends a signed fill request to the passage, drops the local exit, and broadcasts `[:event, :fill, <owner-ctx>, <direction>]`. |
| room | `:fill <broadcast>` | Applies a passage-signed fill broadcast by dropping every local name for that passage. A broadcast signed by anyone else is refused. |
| room | `:look`, `:who?`, `:occupants?`, `:things?`, `:exits?` | Direct room presentation. |
| room | `:say`, `:emote` | Broadcasts an in-world event to every child. |
| room | `:narrate <text>` | Ambient narration, authorised for the owner, `#scheduler`, or the designated `trigger` child. |
| room | `:narrate-to <did> <text>` | The same narration delivered to one child. |
| passage | `:traverse <attestation>` | Verifies the source room's attestation and its embedded intent, checks the lock, approves one destination, and sends `:enter <approval>`. With a house it asks the house for the user ctx and approves with `user`; without one it approves with the attestation. |
| passage | `:traverse <intent>` | Direct traveller intent, accepted only when the passage has a house. Asks the house for the user ctx, then approves a destination as above. |
| passage | `:endpoint <room> ["remove"]` | The room itself registers or removes its endpoint. |
| passage | `:ends?` | The endpoint list. |
| passage | `:traversal?` | The caller's recovery record, or `[:error, "none" | "expired"]`. |
| passage | `:resume` | Re-sends the stored pending step to the destination or the traveller. |
| passage | `:to? <from-room>` | The far end given the caller's room, or `"(none)"`. |
| passage | `:locked?`, `:lock [secret]`, `:unlock <secret>` | Lock state. `:unlock` requires the lock secret or the runtime `global_key`; the owner has no bypass. |
| passage | `:message <slot> <text>` | Sets a narration proposal by short slot. |
| passage | `:fill <signed-request>` | Ends the passage and broadcasts the signed fill to every endpoint. |
| root | `:ctx?`, `:register` | Runtime service ctx and subscriber registration. |
| root | `:prop start <did-url>` | Standard inherited node prop. Sets the full DID-URL entry room reported as `entrance`; ordinary node ownership gates the write. |
| root | `:enter <ctx>` | Redirects: replies `[:entrance, <start-room>]` using root's `start` prop, or `[:deny, reason]` when it is absent or invalid. Never `[:ok, …]`. |

Every node answers the standard read-only getters `:name?`, `:nick?`, and
`:description?`. Rooms override them so an unnamed room reports `Construct`.

A client accepts a `:child` commit only when it carries the live intent's
commit chain and the named parent is the room that signed it. It accepts
`[:narrate, <text>]` from the current room and passage narration from a passage
in the current room's `exits` map whose approval names a room it accepts.

Clients leave a room with argument-free `:leave` when directly entering a
different room. The room remains authoritative for forgetting the child, and
`:leave` is idempotent. A client SHOULD also treat a room broadcast whose child
ctx names a room other than its current room as another place's story: do not
render or cache it, and send that room the same argument-free `:leave`.

## Actor hierarchy

`/ma/node/0.0.1` provides one persisted `children` map keyed by each node's
DID or full actor DID-URL. Rooms filter that map for bare-DID clients, agents,
things, and triggers. Passages are not children: a passage is a top-level node
with a published `endpoints` list, and each room keeps a separate `exits` map of
local name → passage DID-URL published alongside `children` in its ctx. A bare
DID has no identity entity, but remains a node in the room hierarchy.

Parent changes are target-accepted: a child sends `:parent <ctx>`, the target
confirms `:child <ctx>`, the child commits, then informs its old parent. Each
actor verifies `msg.from` before accepting ctx. Revisions provide ordering and
idempotency, not authority.

A room parent keeps its `children` map authoritative: every `:parent <ctx>`
from a known child replaces that child's stored key with the announced ctx,
and the room broadcasts a `:child-ctx <ctx>` event to every actor present so
clients can refresh exactly that child's entry. Every `:child <ctx>` ack
carries the room's own ctx as the nested `parent-ctx`; after a wholesale
rebuild (e.g. `roll-call end`) that snapshot delivers the complete visible
actor list to every child in one message.

Parenting is placement, not ownership. `:set-parent` and `:hold` may change a
movable actor's parent but MUST NOT change its `owner`; an unowned actor remains
unowned after either operation. For an existing movable actor, `:claim` is the
only ownership-changing verb. `:forge` is the sole creation exception: it
initialises the newly created actor's `owner` and `parent` from `msg.from`, so a
forged entity is born into its forger's hand (its genesis proposes itself to
the forger). Owner-gated actions such as locking a container require a prior
claim and never claim implicitly.

A node's handshake is repaired until confirmed. The runtime registers an
entity only after its `:start` hook has run, so an announcement sent from
`:start` can reach a parent that is still loading and be lost as `unknown
entity fragment`. `node.ma` remembers in memory whether the current parent has
acknowledged it this load (a `:child` from the parent). Until it has, every
ordinary inbound message re-announces through `:parent`. Replies are skipped,
so an unreachable parent cannot cause an announce/error-reply loop; after the
ack the check is a no-op. The room cannot repair this itself with a roll-call,
which only contacts children it already knows. Agents also register one
delayed `:phone-home` at `:start` to make recovery prompt when the scheduler
is already up.

While a parent change is pending the repair targets `pending-parent`, not the
committed parent. A room removes a walker when it relays the move answer, so
announcing to that old room would resurrect the walker there. The agent also
marks itself as entering from its final `:enter` until the destination's
`:child` commits: a second `:wander` is refused, and a `:roll-call-child` from
the old room is not answered. A fresh `:start` discards any pending target left
by a previous process and re-announces the committed parent.

A recycled node says goodbye before terminating: it sends its old parent a
departure ctx (`parent: ""`), clears its stored parent, replies
`[:ok, "recycled"]` to the caller, and then calls `ma-end`. `:shutdown` sends
the same departure without clearing the stored parent, so a graceful runtime
shutdown or entity deletion does not leave the node behind in its parent's
`children` map; the next `:start` re-announces it. A client treats the
departure as release of any local held or equipped slot naming that actor.

Two general props modulate relocation and visibility on every node:

- `fixed: true` (set/cleared by the owner via `:prop`) — the node cannot be
  relocated at all. `:hold`, `:set-parent`, `:put`, and the item-side `:take`
  relay all refuse with an error; the node's parent cannot change until the
  owner clears the prop. `:recycle` is a destroy, not a move, and remains
  available to the owner. An unowned node has no owner to defend it, so any
  caller may set its props (mirroring the transfer gate's unowned openness);
  once claimed, only the owner may. Rooms are deliberately stricter: a room's
  props are owner-only and an unowned room refuses every `:prop`, so a room
  must be claimed before it can be named, described, or given a trigger.
- `visible: false` — the node remains a room child (it still receives
  broadcasts and answers direct RPCs such as `:trigger?`) but is never
  published: the room excludes it from `:look`'s children map, from the
  nested parent-ctx snapshots, and from every broadcast (`:arrive`,
  `:leave`, `:child-ctx`, `:dig`, `:say`, `:emote`), so no client ever
  learns of it. The trigger kind defaults to invisible; absent otherwise.

Newly created entities (forge, dig, healed passages) are born with a
kind-prefixed fragment — `<short-kind>-<random>`, e.g. `thing-7b75…`,
`trigger-0cc8…`, `passage-…`, `room-…` — where the short kind is the protocol's
penultimate segment (`/ma/thing/0.0.1` → `thing`). This groups fresh actors in
`@ma/entities` listings; fragments of already existing entities are never
renamed.

An owner may prepare a consent-based transfer with
`:set-recovery-secret <one-time-secret>`. A later
`:claim <one-time-secret>` from an authenticated bare DID atomically sets that
DID as owner and clears the secret; replay therefore fails. Client commands
such as `give <object> to <person>` may distribute that full claim command in
an ordinary text message, but no runtime actor changes ownership merely because
an offer was sent.

## Faucets and virtual items

`/ma/faucet/0.0.1` extends `/ma/thing/0.0.1`. The faucet class entity reports
protocol `/ma/faucet/0.0.1` and kind `thing` so rooms admit it as a movable
thing. A faucet entity is a routing host: its entity `attributes.routing` declares a prefix such as `gold-`, and
the same string must be stored in the class `prefix` prop (runtime attributes
are not injected into plugin config). Configure the class with `:prop`:
`prefix`, `name`, `nick`, `description`, `item-name`, `item-nick`,
`item-description`, and `owner` as appropriate. `name`/`nick`/`description` are
the faucet host's own presentation; the item presentation props describe its
virtual items and fall back to the host values when unset. Without a prefix,
`:mint` refuses.

Items are virtual members of the host: fragment `<prefix><id>` with address
`did:ma:<runtime>#<prefix><id>`. They have no `EntityNode`, mailbox or state of
their own. Each item presents itself as a `/ma/thing/0.0.1` node in the parent's
`children` map, so rooms, containers, and holders treat it like any other
thing. The faucet's `items` prop holds the host's placement records (`parent`,
`pending-parent`, `here`, `parent-ctx`) and is protected from `:prop`. That
registry is host state, not a parallel child collection; the parent's
`children` map remains the sole authoritative relationship.

Container `:contents?` prunes dead local actors with `ma_entity_exists?`. It is
routing-aware in runtime v0.7.13 and newer, so a loaded faucet host keeps its
virtual items from being pruned as absent entities.

Class verbs:

| Verb | Result |
| --- | --- |
| `:mint` | Creates one item, records `pending-parent = msg.from`, announces `:parent` as the item, and replies `[:ok, <item-did-url>]`. Owner-only once the faucet is claimed; unowned faucets accept any caller. |
| `:items?` | Replies with a map from item DID-URL to its current thing ctx. |
| `:prefix?` | Replies with the configured prefix. |
| `:phone-home` | Repairs the class handshake and every item handshake: each committed item re-announces `:parent` to its recorded parent, and each item with a pending target re-proposes to it. This recovers items a parent lost from its `children` (and items still recorded under an avatar after an interrupted transfer). |

Inherited thing/node verbs (`:owner`, `:claim`, `:prop`, `:look`, `:hold`,
`:recycle`, …) address the faucet class entity itself. Every item shares the
item presentation (`item-name`, `item-nick`, `item-description`, falling back
to the host `name`, `nick`, and `description`); item-targeted `:look`, `:about`,
`:name?`, `:nick?`, `:description?` return those values. Changing presentation
props re-announces every item ctx to its committed parent so room/container
child snapshots update. Items are not ownable: item-targeted `:owner`,
`:owner?`, `:claim`, `:prop`, `:behaviour`, `:set-recovery-secret`, `:ctx`, and
`:children?` reply with an error directing the caller to the class.

An item ctx has `actor` (item DID-URL), `kind: "thing"`,
`protocol: "/ma/thing/0.0.1"`, `parent`, the item `name`/`nick`/`description`,
class `visible`, `fixed: #f`, and `here`. Items support the normal thing
handshake and transfer verbs, dispatched by `msg.to` and answered as the item:

| Verb | Result |
| --- | --- |
| `:parent` | Query without args returns the item parent; with a ctx is refused because items have no children. |
| `:child <ctx>` | Refreshes `parent-ctx` from the committed parent, or commits a pending parent, syncs `here` when the parent is a room, and notifies the old parent. |
| `:here <room>` | Parent-only room location cascade. |
| `:where?`, `:parent?`, `:look`, `:about`, `:name?`, `:nick?`, `:description?` | Presentation and placement queries. |
| `:hold` | Same-room gate from the cached room `parent-ctx` children; proposes the caller as parent. |
| `:set-parent <parent> [ctx-map]` | Current-parent/owner/root relocation, or any occupant of the item's parent room; optional ctx-map follows the node shape. |
| `:put` | Avatar-initiated put relay (from the current parent, an occupant of the item's parent room, the class owner, or root), or root-relayed put-ctx that proposes the container. |
| `:take <take-ctx>` | Root-relayed take from the current container; proposes the requestor as holder. |
| `:recycle` | Faucet-owner only (directly or via a room relay); removes the record and sends an item departure ctx (`parent: ""`) to the old parent. |
| `:roll-call-child`, `:phone-home`, `:report-parent` | Standard handshake refresh and repair. |

`:event` broadcasts and unknown verbs aimed at an item are ignored. On
`:shutdown`, the host announces a departure ctx (`parent: ""`) for every
committed item to its parent, so deleting the host does not leave stale child
entries behind. On
`:start`, the host clears interrupted move targets and re-announces each item
to its committed parent, mirroring `node-start-handshake!`. The class-level
`:phone-home` applies the same per-item repair on demand while running:
committed items re-announce to their parent and pending ones re-propose to
their pending target, so a parent can be asked to re-admit a lost item.

Example bootstrap entity:

```yaml
entities:
  gold-faucet:
    kind: /ma/faucet/0.0.1
    attributes:
      routing: gold-
    acl: open
    init: |
      (set-init-prop! "prefix" "gold-")
      (set-init-prop! "name" "Gold coin")
      (set-init-prop! "nick" "gold")
      (set-init-prop! "description" "A shiny gold coin.")
```

## Ctx

A ctx is a plain map, derived fresh from props whenever it is needed — never a
separately stored structure. Every actor publishes its own ctx; children,
rooms, and clients read it.

### Node ctx — thing / agent / container / trigger

Built from a single declaration (`node-ctx-prop-keys` in
`scheme-actor/node.ma`): the identity fields plus every prop-backed attribute.
`register-ctx-props!` consumes the same declaration, so changing any of the
prop-backed fields via `set-prop!` automatically re-announces the ctx to the
parent (`:parent <ctx>`). Adding a new prop-backed attribute to the declaration
is sufficient — there is no second list to keep in sync.

| Field | Type | Source |
| --- | --- | --- |
| `actor` | text (DID-URL) | the node's own address |
| `kind` | text | `thing` / `agent` / `container` / `trigger` / `passage` / `room` |
| `protocol` | text | `/ma/…/0.0.1` |
| `parent` | text (DID-URL) | the proposed or current parent |
| `name` | text | `node-name` (default: actor) |
| `nick` | text | `node-nick` (default: name) |
| `description` | text | `node-description` (default: `"A node."`) |
| `visible` | text `"true"` / `"false"` | `node-visible` (default `"true"`; trigger defaults `"false"`) |
| `fixed` | boolean | `node-fixed?` — `#t` blocks all relocation |
| `here` | text | current room DID-URL, `""` outside a room |

### Passage ctx

A passage is a top-level node with two or more known endpoints. `extend-node-ctx`
in `actors/passage.ma` adds:

| Field | Type | Source |
| --- | --- | --- |
| `endpoints` | list of text | the rooms that have registered this passage |
| `locked` | text `"true"` / `"false"` | `locked?` |

### Room ctx

`room-ctx` in `actors/room.ma`:

| Field | Type | Meaning |
| --- | --- | --- |
| `protocol` | text | `/ma/room/0.0.1` |
| `kind` | text | `"room"` |
| `actor` | text | the room's DID-URL |
| `parent` | text | the root's DID-URL |
| `rev` | number | ctx revision, bumped on every broadcast |
| `name` / `nick` / `description` | text | room identity |
| `children` | map | `actor → child-ctx`, **visible children only** — `visible: false` children are never published |
| `exits` | map | local name → passage DID-URL; passages are not children and are always listed |

### h00man / direct-DID ctx

`did-child-ctx` in `actors/room.ma` — a bare DID presence entry:

| Field | Type | Meaning |
| --- | --- | --- |
| `actor`, `did` | text | the bare DID |
| `parent` | text | the room's DID-URL |
| `kind` | text | `"h00man"` |
| `protocol` | text | `/ma/agent/0.0.1` |
| `name`, `nick`, `description` | text | presence identity |
| `rev` | number | presence revision |

### parent-ctx

Every `:child <ctx>` ack embeds the parent's own ctx as the nested
`parent-ctx` field (`child-ack-ctx` in `scheme-actor/node.ma`) — the room ctx
for rooms, the node ctx otherwise. It is a cached snapshot, never a second
child collection.

### Other small shapes

- `intent` — traveller-signed traversal request: `intent`, `did`, `source`
  (optional for a direct intent), `passage`, `traverseId`, `expiresAt`, and
  optional `issuedAt`, `presenceRev`, `name`, `nick`.
- `attestation` — source-room-signed proof: `location`, `checkedAt`, `child`,
  optional `house`, and the original `intent` bytes.
- `user-ctx` — house-signed proof: `subject`, `location`, `child`, `attributes`,
  `checkedAt`, `expiresAt`, and the original `intent` bytes.
- `approval` — passage-signed routing decision: `destination`, `checkedAt`,
  `expiresAt`, `nonce`, optional `texts`, and exactly one of `attestation` or
  `user`.
- `commit` — destination-signed completion: `commit: "traverse"`, the
  `approval` bytes, optional `redirect` bytes and `repeat: true`, the committed
  `ctx`, and `committedAt`.
- `traversal record` — in-memory passage record keyed by traveller DID:
  `intent`, `attestation`, `user`, `location`, `destination`, `approval`,
  `commit` or `redirect`, `updatedAt`, `expiresAt`.
- `presentation-entry` — projected entry for `who?`/`things?` replies when no
  stored child ctx exists: `actor`, `kind`, `protocol`, `name`, `nick`,
  `description`.

## Roll-call

`:roll-call [begin [seconds]|end]` rebuilds a node's `children` map from the
children that actually answer. It exists because a disconnected client leaves
a tombstone that nothing else removes: an avatar is a bare DID with no
identity entity, so it cannot be probed and never announces its own departure
when a browser tab simply closes.

Only the node's owner or its current parent may start a roll-call. Bare `:roll-call`
reports the state of one in progress.

The algorithm is a shadow-map swap:

1. `begin` opens an **empty** shadow map, marks the roll-call active, and sends
   `:roll-call-child` to every current child. The live `children` map is left
   untouched, so a node under roll-call keeps serving its current tree.
1. Children need no roll-call-specific logic. `:roll-call-child` makes a node
   re-announce to its own cached parent with the ordinary `:parent <ctx>`, so
   the answer is a plain RPC with no parenting side effects. The request must
   come from the current parent; the pinger's identity is the authorisation.
1. While the roll-call is active, every `remember-child!` writes into both the
   live map and the shadow map, and every `forget-child!` deletes from both.
   Because that is the single choke point for admission, a node that *arrives*
   mid-window is captured too, and one that leaves is not resurrected.
1. `end` replaces `children` with the shadow map wholesale. An absent child is
   simply one that never reappeared, and every survivor carries the ctx it
   reported during the window rather than stale stored state.

`begin <seconds>` registers a one-shot `:in` schedule with the runtime
scheduler, which dispatches the end under its own `<runtime>#scheduler`
fragment; that fragment is therefore accepted as a caller for the `end` phase.
Without `seconds`, the roll-call stays open until its initiator ends it.

An empty shadow map at `end` while the live map is non-empty is treated as a
transport failure rather than an empty node: the swap is skipped and the
children are kept.

## Random values

Scheme actors expose two sibling bounded-integer functions. `(random n)` uses
the actor-local deterministic PRNG seeded from runtime metadata. It is suitable
for world behaviour, but not secrets. `(ma-random n)` requests cryptographic
entropy from the runtime's `ma_random_bytes` host function and returns an
unbiased integer in `[0, n)`. Both require one positive integer argument.

`ma-random` fails when the kind does not grant `ma_random_bytes` or the host
cannot provide secure bytes; it never falls back to the actor-local PRNG.

## Signed statements (COSE)

Scheme actors can issue and check portable signed statements with two
primitives:

| Form | Result |
| --- | --- |
| `(sign value)` | opaque `bytes` holding a tagged `COSE_Sign1` |
| `(verify signed-bytes)` | map `{issuer: string, data: bytes}` |

`sign` signs a `bytes` value as-is; any other value is CBOR-encoded first. The
runtime sets the protected `kid` to its own `#sign` method and the payload
`issuer` to the calling entity's DID-URL, then signs with ML-DSA-65. An entity
cannot name a different issuer, and there are no per-entity signing keys: the
host runtime is the signer, and the `issuer` field is the host's attestation of
which local entity acted.

`verify` accepts tagged or untagged `COSE_Sign1` bytes and verifies only the
outer object. A nested `COSE_Sign1` is ordinary `data`; the actor decides
whether to verify it. The host resolves the signer's DID document when the
`kid` names another runtime, and rejects an object whose `kid` is not that
runtime's `#sign` assertion method.

Because a signed object is itself data, signing it again nests the original
statement byte-for-byte inside the new one. Relaying and countersigning is
ordinary composition, not a separate protocol:

```scheme
;; Alice issues an intent; a room verifies it and attests it.
(define intent (sign "alice wants exit42"))

;; The room inspects the attested issuer and decides whether to trust it.
(define verified (verify intent))

;; Attest the original signed object: embed its bytes, never rebuild it.
(define attestation
  (sign (make-map "location" (map-ref (room-ctx) "actor")
                  "intent" intent)))
```

Signing and verification are never automatic. A message carrying signed bytes
is ordinary content; the receiving entity chooses when to call `verify`. The
wire content type `application/cose; cose-type="cose-sign1"` is advisory
metadata, not a dispatch trigger.

A valid signature only says who signed the bytes. It does not make the
statement true or give the signer authority; deciding that remains the
receiver's job. Passage traversal is the standard use: traveller intent, source
room attestation, passage approval, destination commit. The shapes and checks
are in the profile (§3 and §4); this reference describes the shipped verbs.

## Avatar transfer and inventory

An avatar's inventory is an ordinary container created and owned by that
avatar; it has no special runtime kind or container behaviour. Transfer
relationships are authoritative in actor ctx values and the parent/child
handshake. Clients do not maintain a hold slot, pending transfer, queue, or
follow-up state. `hold` and `put` issue ordinary actor requests using the ctx
received from the relevant actor.

## Container locks

A claimed container's owner may call `:lock` and `:unlock` at any time. Calling
`:lock <secret>` locks the container and stores that secret for a non-owner to
use with `:unlock <secret>`. A later `:lock <new-secret>` replaces the secret
immediately, even if the container is already locked. Bare `:lock` leaves an
existing secret unchanged; a container locked without a secret can only be
unlocked by its owner.

## Passage locks

A passage is a single top-level node with known endpoint rooms. Each endpoint
room registers it in its own `exits` map under its own local name. One passage
is one object, and therefore one lock — never one per end, never one per
player.

Passages use the same `:lock <secret>` contract as containers, addressed
directly to the passage. Its owner or any known endpoint may lock it. A locked
passage refuses `:traverse` at once with a terminal error, without contacting a
destination. A lock is global: a traveller holding the secret presents it with
`unlock <name> with <secret>`, which sends `:unlock <secret>` to the passage.
The runtime `global_key` also opens any locked passage.

A locked passage is a door, not a wall. It stops this route only.

## Traversal

A walk is one signed intent and one signed commit. The traveller signs the
intent; the source room attests the traveller's stored child ctx; the passage
approves exactly one destination; the destination commits presence. The
normative checks are in the profile (§3, §4.2).

```text
traveller → source room    [:leave, <intent>]
source room → passage      [:traverse, <attestation>]
passage → destination      [:enter, <approval>]
destination → passage      [:ok, <commit>] | [:redirect, <redirect>]
                           | [:error, { traverseId, reason }]
passage → source room      [:leave, <approval>]
passage → traveller        [:child, <ctx>, <commit>]
```

`traverseId` is minted by the traveller, identifies one movement, and is reused
only to retry that movement. A traveller keeps at most one live intent and
ignores a terminal result for another id.

**Attested form.** A passage without a house uses the source room's
attestation. The source room must have the passage in its `exits`; the
destination needs no registration. The approval carries `attestation` and no
`user`, and the source room removes the traveller when the passage relays the
approval back with `:leave`.

**House-vouched form.** A passage with a `ctx.house` asks that house for a
`user` ctx and uses its `location`; a room's attestation is provenance only.
The approval carries `user` and no `attestation`, and the passage sends `:leave`
to the house-named location room. A direct intent (`[:traverse, <intent>]` from
the traveller) is accepted only by a house-enabled passage. House never admits
anyone; the destination applies its own policy.

**Destination selection.** The passage selects a destination from its known
endpoints, or names another room by local policy. Selection is deterministic for
the same intent and `traverseId`. A destination may answer `[:redirect,
<redirect>]` instead of a commit; the passage follows one redirect and refuses a
second. The redirected room commits with both the approval and the redirect
embedded in its commit.

**Recovery.** A passage keeps one in-memory record per traveller, keyed by
`intent.did`, and replaces it on a new intent. `:traversal?` returns the caller's
record or `"none"`/`"expired"`; `:resume` re-sends the stored `:enter` or
`:child` step. The record is a delivery aid, never authority.

An agent actor is its own traveller: `:wander [direction]` mints the
`traverseId`, signs the intent, and sends it as `:leave` to its current room. It
keeps one traversal in flight and accepts only a `:child <ctx> <commit>` whose
chain names that intent. `:exits?` reads the exits from the room ctx cached in
the last `:child` ack.

A DID already present in the destination room is admitted again regardless of
policy: presence is the claim, so a repeat entry refreshes the existing child
instead of treating it as a new admission.

**Registration is not admission.** A room's `exits` map decides what it shows
and is its consent to be left. A destination's admission policy decides entry.

## Narration

Presence narration is proposed by the passage and sent as `:narrate` to the
destination room, the source (or house-named location) room, and the traveller.
A room accepts passage narration only when the approval's destination, the
proof's `location`, or the redirect destination is that room. It broadcasts to
every child except the traveller. A passage-mediated `:enter` or `:leave` is
otherwise silent: the room does not invent its own arrival or departure event.

The six text slots are:

| Field | Audience |
| --- | --- |
| `leave` | the traveller, on departure |
| `oleave` | the others in the source room |
| `arrive` | the traveller, on arrival |
| `oarrive` | the others in the destination room |
| `nogo` | the traveller, on refusal |
| `onogo` | the others in the source room |

The props are `leave_msg`, `oleave_msg`, `arrive_msg`, `oarrive_msg`,
`nogo_msg`, and `onogo_msg`, set with `:message <slot> <text>` or
`:prop <key> <text>`. The passage may compose its own text from these slots or
send its own. A repeat commit is relayed without narration. The room's own
`:narrate` and `:narrate-to` verbs remain owner, scheduler, and trigger tools
outside traversal.

## Replies and events

Use `ma-reply!` for technical results: queries, metadata, configuration,
structured values, validation, and errors. A room's `:look`, `:who?`,
`:exits?`, and `:things?` responses are reply payloads, not print messages.
A routing host acting as a virtual member uses `ma-send-as!` and `ma-reply-as!`
with the bare member fragment (for example `gold-1-…`); the runtime signs and
attributes the message as that member.

Use `[:event, …]` for world events. Rooms broadcast arrival, departure, speech,
emotes, ambient narration, movement, and completed transfer narration to present
bare DIDs. `[:print, text]` is only a direct, non-broadcast notice. A technical
bare `:ok` may acknowledge an action, but it is not narrative output.

Every node kind inherits a default `:event` handler from `/ma/node/0.0.1`. It
calls the overridable hook `(node-on-event event args msg)`, where `event` is
the event name and `args` is the payload after it — `[:event, :say, ctx, text]`
invokes `(node-on-event :say (list ctx text) msg)`. The default implementation
is a no-op, so any node (thing, container, agent, trigger, …) can react to room
events simply by defining `node-on-event` in its behaviour.

## Build

```sh
make clean
make
make check
```

Generated artefacts live in `dist/` and are not source-controlled.