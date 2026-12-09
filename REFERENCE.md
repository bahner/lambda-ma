# lambda-ma Reference

**Version:** 2.0.0
**Status:** Draft

This is the implementation reference for the shipped lambda-ma actors. The
normative interoperability profile is
[ma-lambda-ma-v1.md](../ma-spec/runtime/ma-lambda-ma-v1.md).

## Bootstrap

The generated bootstrap contains `#root`, `#scheduler`, and the initial
`#concourse` room. `#root` is the only parentless lambda-ma node.

`#root :ctx?` returns a root-issued service map:

```text
{
  runtime: "did:ma:<runtime>",
  root: "did:ma:<runtime>#root",
  scheduler: "did:ma:<runtime>#scheduler",
  rev: 1
}
```

The root itself is a hardcoded local DID-URL and is not an entry in this map.

The `scheduler` service reference names the runtime that *hosts* the actor. A
cross-runtime passage can leave a node's spatial runtime (`here`) naming a
room on another runtime, but scheduler registrations and the matching identity
checks still address the host runtime's `#scheduler`, because only that
scheduler can dispatch back to the entity.

## Entry and room API

There is no identity entity. The bare controlling DID is `msg.from`.

A direct `:enter` takes an optional self-sent actor ctx or nick string and
carries no `traverseId`. A traversal `:enter` carries a movement ctx. There is
no argument-free traversal form.

| Receiver | Verb | Result |
| --- | --- | --- |
| room | `:enter <move-ctx>` | Commits presence when `msg.from` is the traveller and replies with the committed child ctx: `actor`/`did`, `parent`, `name`, `nick`, `description`, `rev`. A delegated form is accepted only from a passage registered in this room's `exits`; it authorises only and never commits. The room replies `:ok` and sends the issued key back to the passage in a `:move`. A public room admits directly; a private room requires a `key` equal to `pending[did].key` for the same `traverseId`, or to `global_key`. A DID that already holds committed presence is re-admitted without a key, and this is checked first: a repeat entry is a presence refresh, not a new admission. |
| room | `:move <move-ctx>` | Movement. A walk request from a present traveller is forwarded to the passage; the passage's answer removes the traveller and hands it the move ctx. A delegated `:move` (`exit` names this room) is accepted only from a registered exit, issues a key, and commits nothing. An accepted answer from an unregistered sender is refused, and a malformed accepted answer is treated as a refusal. |
| room | `:dig <direction> [to <room-or-name>] [back <direction>] [with <code>]` | Owner-only. Creates a passage and, when `to` names no DID-URL, a new room. `back` is the local name the destination room gives the same passage; it defaults to `<direction>`, so the two ends need not share a word. Replies `Dug <direction> to <room> with key <key>` (the new passage's lock secret), then broadcasts `[:event, :dig, <digger-ctx>, <direction>]` once the passage is installed. The digger's client follows that broadcast by walking the direction. |
| room | `:dig <passage-did-url> <name>` | Owner-only. Re-binds a passage in this room's `exits` map under `<name>`, dropping that passage's previous local name. A local rename only: the passage, its lock, and the far room are untouched, and the two rooms name the passage independently. |
| room | `:exit <name> <passage-did-url>` | Binds a local (cosmetic) name to an existing passage in this room's `exits` map; the destination side of a dig uses it. Registering the same passage again replaces its local name. |
| room | `:look`, `:who?`, `:occupants?`, `:things?`, `:exits?` | Direct room presentation. |
| room | `:say`, `:emote` | Broadcasts an in-world event to present DID identities. |
| room | `:narrate <text>` | Ambient narration, authorised for the owner, `#scheduler`, or the designated `trigger` child. |
| room | `:narrate-to <did> <text>` | The same narration delivered to one child. |
| passage | `:move <move-ctx>` | Routes a movement and relays the destination's answer to the `entrance` room, adding `entrance` back onto the answer. Only the `entrance` room may start one. If it cannot route an identified request, it sends a terminal `deny` rather than only an error reply. |
| passage | `:to? <from-room>` | The far end given the caller's room, or `"(none)"`. |
| passage | `:locked?`, `:lock [secret]`, `:unlock <secret>` | Lock state. `:unlock` requires the lock secret or the runtime `global_key`; the owner has no bypass. |
| passage | `:message <slot> <text>` | Sets a narration proposal by short slot. |
| root | `:ctx?`, `:register` | Runtime service ctx and subscriber registration. |
| root | `:enter <move-ctx>` | Redirects: replies `[:entrance, <start-room>]`, or `[:deny, reason]` when no start room is configured. Never `[:ok, …]`. |

Every node answers the standard read-only getters `:name?`, `:nick?`, and
`:description?`. Rooms override them so an unnamed room reports `Construct`.

A client accepts entry context only when the reply corresponds to its newest
entry request and originates from the requested room. It also accepts a `:move`
carrying a live `traverseId`, and `[:event, :narrate, <text>]` from the current
room. Passage narration, when present, must come from a passage in the current
room's `exits` map and carry the live `traverseId`.

Clients leave a room with argument-free `:leave`. A client that commits
presence in a different room SHOULD say goodbye to the room it was in with the
same argument-free form, rather than relying solely on the house handoff; an
unreachable or not-yet-deployed house must not leave a stale child behind. The
room, not the client, remains authoritative for forgetting the child, and
`:leave` is idempotent, so both paths may run. A client SHOULD also treat a
room broadcast whose child ctx names a room other than its current room as
another place's story: do not render or cache it, and send that room the same
argument-free `:leave`.

## Actor hierarchy

`/ma/node/0.0.1` provides one persisted `children` map keyed by each node's
DID or full actor DID-URL. Rooms filter that map for bare-DID clients, agents,
things, and triggers. Passages are not children: a passage is a top-level node
with hardcoded `entrance`/`exit` endpoints, and each room keeps a separate
`exits` map of local name → passage DID-URL published alongside `children` in
its ctx. A bare DID has no identity entity, but remains a node in the room
hierarchy.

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

A passage is a top-level node with two hardcoded endpoints. `extend-node-ctx` in
`actors/passage.ma` adds:

| Field | Type | Source |
| --- | --- | --- |
| `entrance` | text | the room the traveller comes from |
| `exit` | text | the room the traveller goes to |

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

- `move-ctx` — traversal payload: `did`, `traverseId`, `name`, `nick`, and the
  optional `key`, `source`, `entrance`.
- `pending[did]` — in-memory entry grant: `traverseId`, `key`, `arrive`,
  `oarrive`.
- `presentation-entry` — legacy projected entry for `who?`/`things?` replies
  when no stored child ctx exists: `actor`, `kind`, `protocol`, `name`, `nick`,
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
receiver's job. The first standard use is expected to be passage traversal
(intent → room attestation → passage approval); the traversal algorithm itself
is not yet specified.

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

A passage is a single top-level node with ends `entrance` and `exit`; each
endpoint room registers the same object in its own `exits` map under its own
local name. One passage is one object, and therefore one lock — never one per
end, never one per player.

Passages use the same `:lock <secret>` contract as containers, addressed
directly to the passage; its owner or its `entrance` room may lock it. A locked
passage answers a move with `deny` at once, and the `entrance` room fires the
`nogo` event. A lock is global: a traveller holding the secret presents it with
`unlock <name> with <secret>`, which sends `:unlock <secret>` to the passage.
The runtime `global_key` also opens any locked passage.

A locked passage is a door, not a wall. It stops this route only.

## Traversal and entry keys

A walk is `:move` to the room, `:move` to the passage, `:move` to the
destination, then `:enter` by the traveller.

```text
traveller → source room    [:move, { traverseId, direction, key? }]
source room → passage      [:move, { did, traverseId, name, nick, key?, entrance }]
passage → destination      [:move, { …, exit }]
destination → passage      [:move, { traverseId, exit, key }]  |  [ … "deny" … ]
passage → source room      [:move, { traverseId, exit, key, entrance }]  |  [ … "deny" … ]
source room → traveller    [:move, { traverseId, exit, key }]  |  [ … "deny" … ]
traveller → exit room      [:enter, { did, traverseId, name, nick, key }]
```

`traverseId` is minted by the traveller, is ephemeral, and identifies one
intended movement. Every hop carries it unchanged and ignores anything else.
`entrance` on the answer names the room that started the walk, so a room can
recognise the passage's relay as the outcome of its own live traversal rather
than a new walk request. `key` is an admission credential, opaque to forwarders
and read only by the
destination. `entrance` names the room the traveller leaves; `exit` names the
room it enters.

A passage's two endpoint rooms may be hosted on different runtimes. The source
room accepts a terminal answer naming a full room DID-URL on any runtime; only
a redirect proposed by the destination must stay within that destination's own
runtime, so a traversal key is never presented across a redirect boundary.

A passage bounds every accepted walk: if the destination never answers, a
one-shot scheduler timeout sends the source room a terminal `deny` instead. A
traveller therefore cannot wait forever for a lost or unreachable far room.

An agent actor is its own traveller: `:wander [direction]` mints the
`traverseId`, sends the walk ctx to its current room (no direction lets the
room choose an available exit), and completes the returned `:move` answer with
`:enter` at the established exit, presenting the issued `key`. It keeps one
walk in flight, in memory, and ignores a result whose `traverseId` is not
live. Its `:exits?` returns the exits from the room ctx cached in the last
`:child` ack.

Before that `:enter` the traveller sets the destination as its
`pending-parent`. The destination's `:child` ack is a *commit*, and a commit is
only accepted for the pending parent; without it the traveller would keep
naming the room it just left while the destination already lists it.

A traversal narrates the departure exactly once. The source room forgets the
traveller and broadcasts `:leave` when it relays the move answer; the
traveller's later parent-change notification (`:parent` naming the new room)
finds no stored child there, so it is an idempotent no-op. Never narrate
`:leave` for a child that is not stored.

A room that admits a traveller through `:move` keeps the traveller's own ctx
when it is a self-sent actor ctx (`traveller-child-ctx`), so an agent stays an
agent and a thing stays a thing. Only a bare-DID client, whose movement ctx
carries just `did`/`name`/`nick`, gets the synthesised `h00man` presence. The
traversal-only `traverseId` and `key` fields are not stored in the child ctx.

**Pending state.** A destination that accepts a delegated `:move` records
`pending[did] = { traverseId, key, arrive, oarrive }`, in memory only, and the
traveller's `:enter` consumes it. A passage keeps one in-flight record per
`traverseId` so it can match the destination's answer and bound redirects.

A DID already present in the destination room is admitted again regardless of
`key`: presence is the claim, so a repeat entry (for example a client
reconnecting or republishing its identity) refreshes the existing child
instead of requiring a key that first entry already consumed.

**Registration is not admission.** A room's `exits` map decides only what the
room shows. A passage is two-way when both endpoint rooms have registered it;
the far side does that with `:exit <name> <passage-did-url>`.

**Redirects.** An answer whose `exit` names a different room is a redirect. It
must stay on the destination's own runtime, and a traversal follows at most
three.

The break-glass `global_key` is daemon-local: it is set in the runtime's
`ma.yaml`, is never exposed or writable over CRUD, and is injected into the
actor config map that `(ma-get-config-key "global_key")` reads.

## Narration

Presence narration is proposed by the passage and fired by a room as a world
event to all of its children:

| Field | Audience |
| --- | --- |
| `leave` | the traveller, on departure |
| `oleave` | the others in the `entrance` room |
| `arrive` | the traveller, on arrival |
| `oarrive` | the others in the `exit` room |
| `nogo` | the traveller, on refusal |
| `onogo` | the others in the `entrance` room |

Each recipient renders the traveller-facing text when the subject is itself,
otherwise the others-facing text. The passage's text beats the room default, and
the room may override either. Presence narration is one-way.

The props are `leave_msg`, `oleave_msg`, `arrive_msg`, `oarrive_msg`,
`nogo_msg`, and `onogo_msg`, set with `:message <slot> <text>` or
`:prop <key> <text>`.

Passage narration is free-form text describing the journey itself. The
reference room currently sends an `[:event, :narrate, <text>]` notice directly
to the arriving traveller, composed from the traversal grant's `arrive` value. A
passage-originated narration, when implemented, must be accepted only from a
passage in the current room's `exits` map and must carry the live `traverseId`.

## Replies and events

Use `ma-reply!` for technical results: queries, metadata, configuration,
structured values, validation, and errors. A room's `:look`, `:who?`,
`:exits?`, and `:things?` responses are reply payloads, not print messages.

Use `[:event, …]` for world events. Rooms broadcast arrival, departure, speech,
emotes, ambient narration, movement, and completed transfer narration to present
bare DIDs. `[:print, text]` is only a direct, non-broadcast notice. A technical
bare `:ok` may acknowledge an action, but it is not narrative output.

## Build

```sh
make clean
make
make check
```

Generated artefacts live in `dist/` and are not source-controlled.