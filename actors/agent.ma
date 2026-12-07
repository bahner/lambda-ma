; Generic free movable Scheme agent.
; Concrete agents extend this behaviour with movement policy.


(define AGENT_PROTOCOL "/ma/scheme/agent/0.0.1")

; Persistent state accessors. owner/set-owner!/recovery-secret/set-recovery-secret!/
; recovery-secret/set-recovery-secret!/owner-caller? live in node.ma.
(define (name)
  (let ((n (get-prop "name")))
    (if n n "agent")))

(define (description)
  (let ((d (get-prop "description")))
    (if d d "A small movable agent.")))

(define (nick)
  (let ((n (get-prop "nick")))
    (if n n (name))))

(define (set-last-message! text)
  (set-prop! "last-message" text)
  (ma-save-state!))

; ── Wandering ─────────────────────────────────────────────────────────────
; Memory-only: the one traversal this agent has in flight. A restart must not
; leave an agent permanently "moving"; the room and the passage keep their
; in-flight traversal records in memory for the same reason.
(define travel-id "")

(define (travel-pending?)
  (non-empty-string? travel-id))

; Memory-only: we sent the final :enter and are waiting for the destination's
; :child commit. Until it arrives `node-parent` still names the room we left,
; so a second walk must not start and the handshake repair must not re-announce
; there.
(define entering? #f)

(define (movement-pending?)
  (or (travel-pending?) entering?))

; The destination's :child is the commit that ends the movement. node.ma calls
; this hook on every committed parent change (walk, hold, or :set-parent).
(define (node-parent-committed!)
  (set! entering? #f))

; node.ma must not answer the committed parent's roll-call while the move is
; still in flight; the old room has already removed us.
(define (node-parent-change-blocked?)
  entering?)

; The parent room's cached `exits` map (local name -> exit DID-URL). A room
; pushes a fresh :child whenever its exits change, so this snapshot is the
; source for both :exits? and wander's direction check.
(define (room-exits)
  (let ((ctx (parent-ctx)))
    (let ((value (if (map? ctx) (map-ref ctx "exits" #f) #f)))
      (if (map? value) value (make-map)))))

(define (exit-names)
  (map-keys (room-exits)))

(define (exit-entry name)
  (make-map "actor" (canonical-actor (map-ref (room-exits) name))
            "kind" "passage"
            "protocol" "/ma/passage/0.0.1"
            "name" name
            "nick" name
            "description" name))

(define (exit-entries)
  (let loop ((names (exit-names)) (acc '()))
    (if (null? names)
        (reverse acc)
        (loop (cdr names) (cons (exit-entry (car names)) acc)))))

; Movement is self-directed: a free agent may wander, its owner may tell it
; to, and a schedule the agent registered with the runtime's #scheduler may
; drive it. Only that agent can register such a schedule, because the
; scheduler always dispatches back to the sender's own fragment.
(define (movement-caller? msg)
  (or (not (owner))
      (owner-caller? msg)
      (same-actor? (msg-from msg) (scheduler-url))))

; One walk is one move ctx to the room. With no direction the room chooses a
; random exit; the answer arrives later as a :move carrying either `deny` or
; the established exit plus the key to present there.
(define (start-travel! direction)
  (let ((tid (number->string (ma-random 9223372036854775807))))
    (begin
      (set! travel-id tid)
      (ma-send! (node-parent)
                (list :move
                      (if (non-empty-string? direction)
                          (make-map "traverseId" tid "direction" direction)
                          (make-map "traverseId" tid))))
      tid)))

(define (wander! args msg)
  (let ((direction (join-words args)))
    (cond ((movement-pending?)
           (reply-error msg "movement already pending"))
          ((not (movement-caller? msg))
           (reply-error msg "only a free agent or owner may move this agent"))
          ((node-fixed?)
           (reply-error msg "fixed node cannot be moved"))
          ((not (equal? (parent-kind) "room"))
           (reply-error msg (string-append (nick) " is not in a room")))
          ((null? (exit-names))
           (reply-error msg "there are no exits here"))
          ((and (non-empty-string? direction)
                (not (non-empty-string? (map-ref (room-exits) direction #f))))
           (reply-error msg (string-append "no exit named " direction " here")))
          (else
           (begin
             (start-travel! direction)
             (reply-ok msg))))))

; The source room already removed us and the destination holds a grant for
; this traversal; present the key to complete it. A foreign traverseId is an
; abandoned walk and must be ignored, not retried.
;
; The destination is declared as pending-parent before the :enter: its :child
; ack is the confirmation that commits the move. Without that pending value
; the ack is refused and this agent keeps naming the room it just left.
(define (complete-travel! ctx)
  (let ((tid (ctx-text ctx "traverseId"))
        (dest (ctx-text ctx "exit"))
        (key (ctx-text ctx "key"))
        (deny (ctx-text ctx "deny")))
    (if (not (equal? tid travel-id))
        #f
        (begin
          (set! travel-id "")
          (if (and (not (non-empty-string? deny))
                   (non-empty-string? dest))
              (begin
                (set! entering? #t)
                (node-unconfirm-parent!)
                (set-node-pending-parent! dest)
                (ma-send! (canonical-actor dest)
                          (list :enter
                                (map-set (map-set (node-ctx-for-parent dest)
                                                  "traverseId" tid)
                                         "key" key))))
              (begin
                (set! entering? #f)
                (sync-node-here-to-parent!)
                #f))))))

; Direct entry to a room whose DID-URL is already known, as used by the
; bootstrap init payload. Exit-routed movement is :wander; this path has no
; passage, so the destination's own admission rules decide.
(define (enter room)
  (ma-send! (canonical-actor room) (list :enter (node-ctx-for-parent room))))

; A :move from the avatar asks this agent to walk; a :move from the current
; room is the routed answer to that walk. The move ctx distinguishes them.
(define (handle-move! args msg)
  (let ((ctx (if (null? args) #f (car args))))
    (if (and (map? ctx) (non-empty-string? (ctx-text ctx "traverseId")))
        (complete-travel! ctx)
        (wander! args msg))))

(define (ctx-alist-ref ctx key)
  (cond ((null? ctx) #f)
        ((and (pair? (car ctx))
              (equal? (car (car ctx)) key)
              (pair? (cdr (car ctx))))
         (car (cdr (car ctx))))
        (else (ctx-alist-ref (cdr ctx) key))))

(define (recycle! msg)
  (let ((old-parent (node-parent)))
    (begin
      (set-node-parent! "")
      (if (non-empty-string? old-parent)
          (ma-send! (canonical-actor old-parent) (list :parent (node-ctx-for-parent "")))
          #f)
      (ma-end))))

; Room context and movement helpers.
(define (node-protocol) AGENT_PROTOCOL)
(define (node-kind) "agent")
(define (node-name) (name))
(define (node-nick) (nick))
(define (node-description) (description))

; Public methods.
; Concrete agents extend only the hook below; the shared verbs are documented
; once here rather than repeated by every agent that extends this behaviour.
(define (agent-help-extra) "")

(define (agent-help-text)
  (string-append
    (name) " help\n"
    "  :about      show identity and location\n"
    "  :where?     show current parent\n"
    "  :owner      show current owner\n"
    "  :exits?     list exits from the current room\n"
    "  :wander [direction]  walk to another room, or a named exit\n"
    (agent-help-extra)))

(set-rpc-method! :help
  (lambda (args msg)
    (reply-ok-with msg (agent-help-text))))

(set-rpc-method! :about
  (lambda (args msg)
    (reply-ok-with msg
      (string-append
        (name) "\n"
        (description) "\n"
        "owner: " (if (owner) (owner) "(none)") "\n"
        "parent: " (if (equal? (node-parent) "") "(none)" (node-parent))))))

(set-rpc-method! :look
  (lambda (args msg)
    (reply-ok-with msg (string-append (name) "\n" (description)))))

(set-rpc-method! :where?
  (lambda (args msg)
    (reply-ok-with msg (if (equal? (node-parent) "") "(none)" (node-parent)))))

(set-internal-rpc-method! :report-parent handle-node-report-parent!)

(set-rpc-method! :owner handle-node-owner)
(set-rpc-method! :owner? handle-node-owner?)

(set-internal-rpc-method! :print
  (lambda (args msg)
    (set-last-message! (join-words args))))

(set-rpc-method! :exits?
  (lambda (args msg)
    (reply-ok-with msg (exit-entries))))

(set-cmd-method! :move handle-move!)

(set-cmd-method! :wander wander!)

(set-rpc-method! :set-recovery-secret handle-node-set-recovery-secret!)

(set-cmd-method! :claim handle-node-claim!)

; Avatar-initiated item moves (:put) and root-relayed item takes (:take) share
; one node.ma body each — identical for thing/agent/trigger.
(set-rpc-method! :put handle-node-put!)
(set-cmd-method! :take handle-node-take-relay!)

; Parent-mediated transfer: the agent proposes itself to a new (non-room)
; parent, e.g. being picked up as an object. Shared body lives in node.ma as
; handle-node-set-parent!. Room entry is a distinct protocol (:ctx/:enter,
; below) with its own occupancy/exit checks and is NOT folded in here.
(set-cmd-method! :set-parent handle-node-set-parent!)

; :hold implicitly targets the caller (msg-from) as new parent - no argument.
; Shared body lives in node.ma as handle-node-hold!.
(set-cmd-method! :hold handle-node-hold!)

(set-cmd-method! :recycle
  (lambda (args msg)
        (let ((did (node-effective-did args msg))
          (rest (node-effective-args args msg)))
      (cond ((not (null? rest))
             (reply-error msg "usage: :recycle <did>"))
            ((not (node-recycle-caller-authorised? did msg))
             (reply-error msg "only owner may recycle this agent"))
            (else
             (recycle! msg))))))

; Schedules are runtime-process state: a restart discards every registered job,
; so recurring work is re-registered from :start, which fires on every load
; (ma-schedules-v1 §2.2/§6). Concrete agents extend this hook and also invoke
; it at the end of their own source, so registration does not depend on the
; lifecycle signal alone; their started-at guards make the two paths
; idempotent within one runtime process.
(define (agent-schedules!) #f)

; A :start announcement can be dropped while the room is still loading (the
; runtime registers an entity only after its :start has run). Ask for one
; delayed retry so recovery is prompt; node.ma's before-dispatch! keeps
; re-announcing on ordinary traffic until the parent acknowledges, so this
; one-shot is a promptness aid, not the repair mechanism. The started-at guard
; keeps it one-shot per runtime process.
(define (agent-phone-home-schedule!)
  (let ((key "schedule:phone-home:started-at"))
    (if (scheduled-this-runtime? key)
        #f
        (begin
          (mark-scheduled! key)
          (ma-send! (scheduler-url) (list "phone-home" :in "15s" :phone-home))))))

(define (on-signal term)
  (cond ((equal? (verb-of term) :start)
         (begin
           (node-start-handshake!)
           (agent-phone-home-schedule!)
           (agent-schedules!)))
        ((equal? (verb-of term) :shutdown)
         (ma-save-state!))
        (else #f)))
