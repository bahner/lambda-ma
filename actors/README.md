# Lambda-ma Actor Protocol

Lambda-ma is a direct-DID world profile.

## World actors

- `#root` and `#scheduler` are metanames in this document. Actor messages
  always use their configured full DID-URLs.
- Root is the local trust anchor. Its `:ctx?` reply is the runtime service
  directory and contains full DID-URLs only. `:enter` on root replies
  `[:entrance, <room>]` naming the room in root's optional `start` entity prop
  (a full DID-URL), or `[:deny, reason]` when it is absent or invalid; root
  never admits anyone itself. Only `#root` is required in a given runtime.
- Rooms own local bare-DID presence, exits, presentation, and room policy.
- Exits return direct DID traversal results; the DID then enters the target
  room directly.
- Agents, things, and containers are ordinary node actors with full DID-URLs.

## Entry and presence

A bare DID sends `:enter` to a room. The room records DID presence as a child
keyed by that DID, broadcasts only when its own policy says so, and replies with
the committed `{ parent, name, nick, description, rev }` ctx value. A client
accepts only the reply matching its active request from that addressed room.

DID presence is room-local state stored in the room's single `children` map. It
is not an entity, but it is a node child like any actor; a bare-DID client has
no identity actor behind it.

A client with no known room address sends `:enter` to `#root` instead. Root
replies `[:entrance, <room>]`, naming the room in root's `start` entity prop
(`entrance` in the runtime ctx), or `[:deny, reason]` when the prop is absent
or invalid. The bootstrap sets `start` to `#concourse`.

## Authority and transfer

`msg.from` authenticates the caller. Visible labels are lookup input only; after
resolution, actor workflows use full DID-URLs. A movable child requests
`:parent <ctx>` from a candidate parent, accepts `:child <ctx>`, commits its
parent, then informs the previous parent. Valid retries are idempotent.

Parentage is placement, not ownership. `:set-parent` and `:hold` never change
an existing actor's owner; `:claim` is the explicit ownership transition.
`:forge` creates the sole exception by setting the new actor's initial owner
and parent to `msg.from`, so a forged entity is born into its forger's hand.
Owner-gated policy such as container locking must require that existing owner
and must not claim implicitly.

`:recycle` sends the old parent a departure ctx (`parent: ""`), clears the
stored parent, replies `[:ok, "recycled"]`, and then terminates the entity.
`:shutdown` sends the same departure without clearing the stored parent so a
graceful stop or entity deletion leaves no stale child behind; the next
`:start` re-announces the node.

## Container locks

Only a claimed container's owner can lock it. `:lock <secret>` also replaces
the optional stored unlock secret, allowing any caller holding that value to
call `:unlock <secret>`. The owner can always call `:unlock` without a secret;
bare `:lock` is idempotent and preserves an existing stored secret.

## Passage locks

A passage is a single top-level node with known endpoint rooms; each room
references it by a cosmetic local name in its own `exits` map. Its owner or any
endpoint room may lock it directly with `:lock <secret>`. Any caller holding
that secret, or the runtime `global_key`, may `:unlock <secret>`, which opens
the passage for everyone (a lock is global, never per player). There is no
owner unlock bypass: the owner and endpoint rooms present the secret too, so the
gate is testable. A locked passage refuses a traversal at once with a terminal
error and sends the traveller the `nogo` text (the `nogo_msg` prop, default
`This is not the way.`). The traveller stays in the source room.

## Traversal

A walk is one signed intent and one signed commit. The traveller sends
`[:leave, <intent>]` to the source room; the room verifies presence, signs an
attestation, and sends `[:traverse, <attestation>]` to the passage. The passage
selects one destination and sends `[:enter, <approval>]`. The destination
commits, signs a commit, and replies `[:ok, <commit>]`. The passage then sends
the source room `[:leave, <approval>]` and the traveller `[:child, <ctx>,
<commit>]`. The passage never moves anyone; it orchestrates.

A passage without a house approves with the source room's attestation. A
passage with a house asks it for a fresh user ctx and approves with that instead;
the source room's attestation is provenance only. A direct intent from the
traveller is accepted only by a house-enabled passage. A destination may redirect
once; the redirected room commits with both the approval and the redirect. A
passage's endpoints may be hosted on different runtimes.

An actor can be its own traveller. An agent's `:wander [direction]` mints the
`traverseId`, signs the intent, and sends it as `:leave` to its current room
(omitting `direction` lets the room pick an available exit). It accepts only a
`:child <ctx> <commit>` whose chain names that intent, keeps one traversal in
flight, and reads `:exits?` from the room ctx cached in its last `:child` ack.

A dig reports its direction in the room's `:dig` broadcast only after the
passage is installed. The digger's own client follows that broadcast by walking
the named direction; other occupants only see the narration. `dig ... back
<direction>` is the explicit two-way switch; without `back` only the source room
registers the passage, so a one-way dig can still enter a public destination
while the destination keeps its own `exits` map.

A room is public unless `public` is present and falsy. A room created by `:dig`
starts `public: false` (under construction), so a passage cannot place a
traveller there until its builder opens it or configures a redirect. A private
room admits a passage approval only through its own admission policy; the
runtime break-glass `global_key` admits a direct entry, never a passage entry.
`:dig` mints the new passage's lock secret and reports it; that secret opens the
passage, not the room. Registration and admission are separate: a source room's
`exits` map is its consent to be left, and the destination's policy decides
entry. The `global_key` is daemon-local: set it in the runtime's `ma.yaml`,
where it is protected from CRUD, and it is injected into the actor config map
read by `(ma-get-config-key "global_key")`.

A DID that already holds committed presence in a room is re-admitted without
policy: presence is the claim. A DID that is not already present is admitted
only by the room's policy (public, redirect, or the global key for direct entry).

## Faucets and virtual items

`/ma/faucet/0.0.1` extends `/ma/thing/0.0.1`. A faucet entity is a routing host
with `attributes.routing: <prefix>` and a matching `prefix` prop. `:mint`
creates virtual member items addressed as `did:ma:<runtime>#<prefix><id>`; the
faucet records their `parent`, `pending-parent`, `here`, and `parent-ctx` in its
`items` prop, while each parent room/container keeps the authoritative child
ctx in its own `children` map. Items present as `/ma/thing/0.0.1` nodes and
support the normal parent handshake, `:hold`, `:set-parent`, `:put`, `:take`,
`:here`, `:where?`, `:roll-call-child`, `:phone-home`, and owner-only
`:recycle`. The class's own `:phone-home` also repairs every item handshake,
re-announcing committed items and re-proposing pending ones, which recovers
items a parent no longer lists in `children`. Every item shares the item
presentation (`item-name`, `item-nick`,
`item-description`, falling back to the faucet host's `name`, `nick`,
`description`), is not ownable, and refuses class-only verbs such as `:owner`,
`:claim`, and `:prop`. Changing presentation props re-announces each item ctx
to its committed parent, and `:shutdown` sends item departures. Hosts send and
reply as an item with the bare member fragment via `ma-send-as!` and
`ma-reply-as!`.

## Replies and events

Actor inspection and control use RPC replies. World narration uses the
`[:event, …]` envelope: arrival, departure, speech, emotes, ambient room
narration (`:narrate`), and movement and visible actor transfer are room
broadcasts. `[:print, text]` is only a direct, non-broadcast notice. A client-side
command library may send direct room RPC, but it does not proxy commands or
generate a second narrative for an acknowledged action.

## Ctx rules

All cross-boundary actor references are full DIDs or DID-URLs. A ctx payload
does not grant authority. A sender must match the relevant DID or DID-URL before
any ctx fields or revisions are considered.