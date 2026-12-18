; Faucet actor behaviour.
; Composed after thing.ma: stdlib → actor → state → node → thing → faucet.
;
; A faucet is a thing whose entity owns a routing prefix (`attributes.routing`;
; the same string must also be stored in the `prefix` prop). It mints virtual
; member items: fragments `<prefix><id>` routed to this host by the runtime.
; Items have no entity of their own; their placement records live in this
; actor's `items` prop, while the parent room, container, or holder keeps the
; authoritative child ctx in its own `children` map. Each item presents itself
; as an ordinary /ma/thing/0.0.1 node.
;
; Owner and props belong to the faucet class, never to an individual item.
; The host's own `name`/`nick`/`description` present the faucet; the shared
; `item-name`/`item-nick`/`item-description` props present its items (falling
; back to the host values when unset). Every item from a faucet therefore
; looks the same and is not ownable.

(define FAUCET_PROTOCOL "/ma/faucet/0.0.1")

(define (node-protocol) FAUCET_PROTOCOL)

; The faucet host's own presentation.
(define (name)
  (let ((n (get-prop "name")))
    (if n n "faucet")))

(define (description)
  (let ((d (get-prop "description")))
    (if d d "A faucet of identical things.")))

(define (nick)
  (let ((n (get-prop "nick")))
    (if n n (name))))

; Item presentation is configured separately (`item-name`, `item-nick`,
; `item-description`) so the faucet host (the tap) and its minted items (the
; drops) can have different names. Unset item-* props fall back to the host
; presentation for existing faucets.
(define (item-name)
  (let ((n (get-prop "item-name")))
    (if (non-empty-string? n) n (name))))

(define (item-nick)
  (let ((n (get-prop "item-nick")))
    (if (non-empty-string? n) n (item-name))))

(define (item-description)
  (let ((d (get-prop "item-description")))
    (if (non-empty-string? d) d (description))))

; Item records are host state, not a child collection. Protect them (and the
; fragment sequence) from :prop so the class cannot accidentally corrupt its
; own member registry.
(define faucet-base-protected-prop? protected-prop?)
(define (protected-prop? key)
  (or (faucet-base-protected-prop? key)
      (member-string? key '("items" "item-seq"))))

; ── Class and item identity ───────────────────────────────────────────────

; The host entity's routing prefix. The runtime's attributes.routing is not
; injected into plugin config, so the faucet keeps its matching copy here.
(define (faucet-prefix)
  (let ((p (get-prop "prefix")))
    (if (non-empty-string? p) p "")))

(define (item-url frag)
  (string-append (host-runtime) "#" frag))

(define (url-fragment url)
  (let ((parts (string-split url "#")))
    (if (and (pair? parts) (pair? (cdr parts)) (null? (cdr (cdr parts))))
        (let ((fragment (car (cdr parts))))
          (if (non-empty-string? fragment) fragment #f))
        #f)))

(define (faucet-item-fragment? fragment)
  (let ((prefix (faucet-prefix)))
    (and (non-empty-string? prefix)
         (non-empty-string? fragment)
         (string-prefix? prefix fragment))))

; A message routed to this host is class-addressed when msg.to is the host
; entity itself, and item-addressed when msg.to is a full DID-URL on this
; host runtime whose fragment carries the configured prefix.
(define (faucet-item-target msg)
  (let* ((to (msg-to msg))
         (fragment (if (is-did-url? to) (url-fragment to) #f)))
    (if (and (non-empty-string? fragment)
             (equal? (actor-runtime to) (host-runtime))
             (not (same-actor? to (self)))
             (faucet-item-fragment? fragment))
        fragment
        #f)))

; ── Item registry (persisted props) ───────────────────────────────────────

(define (items-map)
  (prop-map "items"))

(define (set-items-map! items)
  (set-prop-map! "items" items))

(define (item-record frag)
  (let ((rec (map-ref (items-map) frag #f)))
    (if (map? rec) rec #f)))

(define (set-item-record! frag rec)
  (set-items-map! (map-set (items-map) frag rec)))

(define (delete-item-record! frag)
  (set-items-map! (map-delete (items-map) frag)))

(define (item-text-field rec key)
  (let ((value (map-ref rec key #f)))
    (if (non-empty-string? value) value "")))

(define (item-parent frag)
  (let ((rec (item-record frag)))
    (if rec
        (let ((value (item-text-field rec "parent")))
          (if (non-empty-string? value) (canonical-actor value) ""))
        "")))

(define (item-pending-parent frag)
  (let ((rec (item-record frag)))
    (if rec
        (let ((value (item-text-field rec "pending-parent")))
          (if (non-empty-string? value) (canonical-actor value) ""))
        "")))

(define (item-here frag)
  (let ((rec (item-record frag)))
    (if rec (item-text-field rec "here") "")))

(define (item-parent-ctx frag)
  (let ((rec (item-record frag)))
    (if rec
        (let ((ctx (map-ref rec "parent-ctx" #f)))
          (if (map? ctx) ctx (make-map)))
        (make-map))))

(define (item-set-field! frag key value)
  (let ((rec (item-record frag)))
    (if rec
        (begin
          (set-item-record! frag (map-set rec key value))
          #t)
        #f)))

; ── Item ctx and messaging ────────────────────────────────────────────────

; Items are plain /ma/thing/0.0.1 nodes. Their presentation fields come from
; the item-* props (falling back to the host presentation), so changing them
; updates every item at once without renaming the faucet itself. `parent` is
; the target-parent argument, or "" for a departure ctx.
(define (item-ctx-for-parent frag target-parent)
  (make-map
    "actor" (item-url frag)
    "kind" "thing"
    "protocol" "/ma/thing/0.0.1"
    "parent" (canonical-actor target-parent)
    "name" (item-name)
    "nick" (item-nick)
    "description" (item-description)
    "visible" (node-visible)
    "fixed" #f
    "here" (item-here frag)))

(define (item-send! frag target term)
  (ma-send-as! (canonical-actor target) term frag))

(define (item-reply-ok msg frag)
  (ma-reply-as! msg :ok frag))

(define (item-reply-ok-with msg frag payload)
  (ma-reply-as! msg (list :ok payload) frag))

(define (item-reply-error msg frag text)
  (ma-reply-as! msg (list :error text) frag))

(define (item-reply-bad-verb msg frag verb)
  (item-reply-error
    msg
    frag
    (string-append "faucet items do not support " (symbol->string verb)
                   "; address the faucet class instead")))

; Item presentation props change item ctxs, not this host's child collection.
; Re-announce every item's ctx to its committed parent so rooms, containers,
; and held-slot caches see the new name/nick/description immediately.
(register-ctx-props! (list "item-name" "item-nick" "item-description"))

(define faucet-base-ctx-props-changed! ctx-props-changed!)

(define (item-refresh-parent-ctxs!)
  (let loop ((entries (map->alist (items-map))))
    (if (null? entries)
        #f
        (let* ((frag (car (car entries)))
               (parent (item-parent frag)))
          (if (non-empty-string? parent)
              (item-send! frag parent (list :parent (item-ctx-for-parent frag parent)))
              #f)
          (loop (cdr entries))))))

(define (ctx-props-changed! keys)
  (faucet-base-ctx-props-changed! keys)
  (item-refresh-parent-ctxs!))

; ── Per-item parent handshake ─────────────────────────────────────────────

(define (item-parent-admissible? frag target)
  (and (is-did-url? target)
       (not (same-actor? target (item-url frag)))))

(define (item-hold-admissible? frag target)
  (and (is-did-url? target)
       (not (same-actor? target (item-url frag)))))

(define (item-propose-parent! frag target)
  (let ((target (canonical-actor target)))
    (if (item-parent-admissible? frag target)
        (begin
          (item-set-field! frag "pending-parent" target)
          (item-send! frag target (list :parent (item-ctx-for-parent frag target)))
          #t)
        #f)))

(define (item-propose-hold! frag target)
  (let ((target (canonical-actor target)))
    (if (item-hold-admissible? frag target)
        (begin
          (item-set-field! frag "pending-parent" target)
          (item-send! frag target (list :parent (item-ctx-for-parent frag target)))
          #t)
        #f)))

(define (item-announce-parent! frag)
  (let ((parent (item-parent frag)))
    (if (non-empty-string? parent)
        (item-send! frag parent (list :parent (item-ctx-for-parent frag parent)))
        #f)))

(define (item-repair-parent-handshake! frag)
  (let ((pending (item-pending-parent frag)))
    (cond ((non-empty-string? pending)
           (item-propose-parent! frag pending))
          ((non-empty-string? (item-parent frag))
           (item-announce-parent! frag))
          (else #f))))

; Does `did` appear in the cached children map of the item's parent room?
; This is the same room snapshot :hold already trusts; it is false for a
; non-room parent, so a held item never authorises a third party this way.
(define (item-room-has-child? frag did)
  (let ((pctx (item-parent-ctx frag)))
    (and (equal? (ctx-text pctx "kind") "room")
         (let loop ((ctxs (map-values (map-ref pctx "children" (make-map)))))
           (cond ((null? ctxs) #f)
                 ((same-actor? (ctx-text (car ctxs) "actor") did) #t)
                 (else (loop (cdr ctxs))))))))

(define (item-same-room-as-parent? frag did)
  (or (not (equal? (ctx-text (item-parent-ctx frag) "kind") "room"))
      (item-room-has-child? frag did)))

(define (item-apply-parent-ctx frag ctx)
  (let* ((rec (item-record frag))
         (nested (map-ref ctx "parent-ctx" #f))
         (updated (if (map? nested)
                      (map-set rec "parent-ctx" nested)
                      (map-delete rec "parent-ctx")))
         (kind (if (map? nested) (ctx-text nested "kind") ""))
         (parent (item-parent frag))
         (with-here (if (and (equal? kind "room")
                             (non-empty-string? parent)
                             (not (equal? (item-here frag) parent)))
                        (map-set updated "here" parent)
                        updated)))
    (set-item-record! frag with-here)))

; A refresh from the committed parent, or a commit from the pending target.
; On commit the old parent is told the item has moved on; a departure from
; that parent is only narrated when it actually forgets a stored child.
(define (item-handle-child frag args msg)
  (cond ((null? args)
         (item-reply-error msg frag "faucet items have no children"))
        ((not (null? (cdr args)))
         (item-reply-error msg frag "usage: :child <ctx>"))
        (else
         (let* ((ctx (car args))
                (actor (ctx-text ctx "actor"))
                (target (ctx-text ctx "parent"))
                (current (item-parent frag))
                (pending (item-pending-parent frag)))
           (cond ((not (and (map? ctx)
                            (same-actor? actor (item-url frag))
                            (is-did-url? target)))
                  (item-reply-error msg frag "child ctx must name this item and a parent"))
                 ((not (same-actor? (msg-from msg) target))
                  (item-reply-error msg frag "child ctx must come from target parent"))
                 ((same-actor? current target)
                  (begin
                    (item-apply-parent-ctx frag ctx)
                    (item-reply-ok msg frag)))
                 ((and (non-empty-string? pending)
                       (same-actor? pending target))
                  (begin
                    (let* ((rec (item-record frag))
                           (nested (map-ref ctx "parent-ctx" #f))
                           (updated (if (map? nested)
                                        (map-set rec "parent-ctx" nested)
                                        (map-delete rec "parent-ctx")))
                           (kind (if (map? nested) (ctx-text nested "kind") ""))
                           (with-here (if (and (equal? kind "room")
                                               (not (equal? (item-here frag) target)))
                                          (map-set updated "here" target)
                                          updated))
                           (final (map-set (map-set with-here "parent" target)
                                           "pending-parent" "")))
                      (set-item-record! frag final)
                      (if (and (non-empty-string? current)
                               (not (same-actor? current target)))
                          (item-send! frag current
                                      (list :parent (item-ctx-for-parent frag target)))
                          #f))
                    (item-reply-ok msg frag)))
                 (else
                  (item-reply-error msg frag "child ctx must name self and come from target parent")))))))

(define (item-handle-here frag args msg)
  (let ((parent (item-parent frag))
        (pending (item-pending-parent frag)))
    (cond ((not (and (pair? args) (null? (cdr args))))
           (item-reply-error msg frag "usage: :here <room-did-url>"))
          ((not (is-did-url? (car args)))
           (item-reply-error msg frag ":here requires a room DID-URL"))
          ((not (or (same-actor? (msg-from msg) parent)
                    (and (non-empty-string? pending)
                         (same-actor? (msg-from msg) pending))))
           (item-reply-error msg frag "only parent may send :here"))
          (else
           (begin
             (item-set-field! frag "here" (canonical-actor (car args)))
             (item-reply-ok msg frag))))))

(define (item-parent-text frag)
  (let ((parent (item-parent frag)))
    (if (equal? parent "") "(none)" parent)))

; ── Item movement and lifecycle verbs ─────────────────────────────────────

(define (item-delegated-did-arg? frag args msg)
  (and (not (null? args))
       (is-did? (car args))
       (or (local-actor-ref? (msg-from msg))
           (same-actor? (msg-from msg) (item-parent frag)))))

(define (item-effective-did frag args msg)
  (if (item-delegated-did-arg? frag args msg) (car args) (msg-from msg)))

(define (item-effective-args frag args msg)
  (if (item-delegated-did-arg? frag args msg) (cdr args) args))

(define (item-transfer-caller-authorised? frag did msg)
  (or (same-actor? (msg-from msg) (item-parent frag))
      (equal? (item-parent frag) "")
      ; Items are not ownable, so an item lying in a room has no owner to
      ; defend it: any occupant of that room may move it, exactly like :hold.
      (item-room-has-child? frag (msg-from msg))
      (and (non-empty-string? (owner))
           (equal? (owner) did)
           (equal? (msg-from msg) (owner)))
      (same-actor? (msg-from msg) (root))))

(define (item-handle-hold frag args msg)
  (let ((did (msg-from msg)))
    (cond ((not (null? args))
           (item-reply-error msg frag "usage: :hold"))
          ((not (is-did-url? did))
           (item-reply-error msg frag "hold requires a DID-URL caller"))
          ((not (item-same-room-as-parent? frag did))
           (begin
             (item-announce-parent! frag)
             (item-reply-error msg frag "hold refused: not in the same room, try again")))
          ((item-propose-hold! frag did)
           (item-reply-ok-with msg frag "hold requested"))
          (else
           (item-reply-error msg frag "hold refused")))))

(define (item-handle-set-parent frag args msg)
  (let ((did (item-effective-did frag args msg))
        (rest (item-effective-args frag args msg)))
    (cond ((not (item-transfer-caller-authorised? frag did msg))
           (item-reply-error msg frag "set-parent must be requested by current parent"))
          ((null? rest)
           (item-reply-error msg frag "usage: :set-parent <target-parent-did-url> [ctx-map]"))
          ((not (is-did-url? (car rest)))
           (item-reply-error msg frag "set-parent requires target parent as DID-URL"))
          ((and (not (null? (cdr rest)))
                (not (null? (cdr (cdr rest)))))
           (item-reply-error msg frag "set-parent accepts at most one optional ctx-map"))
          ((and (not (null? (cdr rest)))
                (not (node-valid-transfer-ctx? (car (cdr rest)))))
           (item-reply-error msg frag "ctx-map must include non-empty parent, kind, protocol, name, nick, description"))
          ((item-propose-parent! frag (car rest))
           (item-reply-ok-with msg frag "set-parent requested"))
          (else
           (item-reply-error msg frag "target parent is not admissible")))))

(define (item-handle-put frag args msg)
  (cond ((same-actor? (msg-from msg) (root))
         (cond ((not (and (not (null? args)) (map? (car args))))
                (item-reply-error msg frag "usage: :put <put-ctx>"))
               ((item-propose-parent! frag (map-ref (car args) "container" ""))
                (item-reply-ok msg frag))
               (else
                (item-reply-error msg frag ":put requires a container DID-URL"))))
        (else
         (let ((caller (item-effective-did frag args msg))
               (rest (item-effective-args frag args msg)))
           (cond ((not (item-transfer-caller-authorised? frag caller msg))
                  (item-reply-error msg frag "not authorised to put this item"))
                 ((null? rest)
                  (item-reply-error msg frag "usage: :put <container-did-url>"))
                 ((not (is-did-url? (car rest)))
                  (item-reply-error msg frag ":put requires a container DID-URL"))
                 (else
                  (let* ((container (canonical-actor (car rest)))
                         (id (generate-transfer-id))
                         (put-ctx (make-map "action" "put"
                                            "id" id
                                            "requestor" caller
                                            "item" (item-url frag)
                                            "container" container)))
                    (item-send! frag (root) (list :put-request put-ctx))
                    (item-reply-ok-with msg frag id))))))))

(define (item-handle-take frag args msg)
  (if (and (not (null? args)) (map? (car args)))
      (let* ((take-ctx (car args))
             (container (map-ref take-ctx "container" ""))
             (requestor (map-ref take-ctx "requestor" "")))
        (if (and (non-empty-string? container)
                 (same-actor? container (item-parent frag))
                 (same-actor? (msg-from msg) (actor-runtime-root container)))
            (item-propose-hold! frag requestor)
            #f))
      #f))

(define (item-recycle-caller-authorised? frag did msg)
  (let ((o (owner)))
    (and (non-empty-string? o)
         (equal? o did)
         (or (same-actor? (msg-from msg) (item-parent frag))
             (equal? (msg-from msg) o)))))

(define (item-handle-recycle frag args msg)
  (let ((did (item-effective-did frag args msg))
        (rest (item-effective-args frag args msg)))
    (cond ((not (null? rest))
           (item-reply-error msg frag "usage: :recycle <did>"))
          ((not (item-recycle-caller-authorised? frag did msg))
           (item-reply-error msg frag "only the faucet owner may recycle this item"))
          (else
           (let ((old-parent (item-parent frag)))
             (delete-item-record! frag)
             (if (non-empty-string? old-parent)
                 (item-send! frag old-parent (list :parent (item-ctx-for-parent frag "")))
                 #f)
             (item-reply-ok msg frag))))))

(define (item-handle-roll-call frag args msg)
  (cond ((not (null? args))
         (item-reply-error msg frag "usage: :roll-call-child"))
        ((not (same-actor? (msg-from msg) (item-parent frag)))
         (item-reply-error msg frag "roll-call-child must be requested by current parent"))
        (else
         (begin
           (item-announce-parent! frag)
           (item-reply-ok msg frag)))))

(define (item-handle-phone-home frag args msg)
  (cond ((not (null? args))
         (item-reply-error msg frag "usage: :phone-home"))
        (else
         (begin
           (item-repair-parent-handshake! frag)
           (item-reply-ok msg frag)))))

(define (item-handle-report-parent frag args msg)
  (if (and (not (null? args))
           (null? (cdr args))
           (same-actor? (car args) (item-parent frag)))
      (item-repair-parent-handshake! frag)
      #f))

(define (item-handle-text-property frag args msg value)
  (if (null? args)
      (item-reply-ok-with msg frag value)
      (item-reply-error msg frag "faucet items share their item presentation; set item-name/item-description on the faucet class")))

(define (item-handle-class-query frag args msg value)
  (item-reply-ok-with msg frag value))

(define (item-handle-parent-query frag args msg)
  (if (null? args)
      (item-reply-ok-with msg frag (item-parent-text frag))
      (if (null? (cdr args))
          (item-reply-error msg frag "faucet items have no children")
          (item-reply-error msg frag "usage: :parent [ctx]"))))

(define (item-handle-parent? frag args msg)
  (if (null? args)
      (item-reply-ok-with msg frag (item-parent-text frag))
      (item-reply-error msg frag "usage: :parent?")))

(define (item-handle-where? frag args msg)
  (if (null? args)
      (item-reply-ok-with msg frag (item-parent-text frag))
      (item-reply-error msg frag "usage: :where?")))

(define (item-handle-look frag args msg)
  (item-reply-ok-with msg frag (string-append (item-name) "\n" (item-description))))

(define (item-handle-about frag args msg)
  (item-reply-ok-with
    msg
    frag
    (string-append
      (item-name) "\n"
      (item-description) "\n"
      "parent: " (item-parent-text frag) "\n"
      "faucet: " (canonical-actor (self)))))

; ── Item dispatch ─────────────────────────────────────────────────────────

(define (handle-faucet-item frag msg)
  (let* ((term (msg-content msg))
         (verb (verb-of term))
         (args (args-of term)))
    (cond ((not (item-record frag))
           (item-reply-error msg frag "unknown faucet item"))
          ((equal? verb :event) #f)
          ((equal? verb :parent) (item-handle-parent-query frag args msg))
          ((equal? verb :parent?) (item-handle-parent? frag args msg))
          ((equal? verb :child) (item-handle-child frag args msg))
          ((equal? verb :here) (item-handle-here frag args msg))
          ((equal? verb :where?) (item-handle-where? frag args msg))
          ((equal? verb :look) (item-handle-look frag args msg))
          ((equal? verb :about) (item-handle-about frag args msg))
          ((equal? verb :name?) (item-handle-class-query frag args msg (item-name)))
          ((equal? verb :nick?) (item-handle-class-query frag args msg (item-nick)))
          ((equal? verb :description?) (item-handle-class-query frag args msg (item-description)))
          ((equal? verb :name) (item-handle-text-property frag args msg (item-name)))
          ((equal? verb :description) (item-handle-text-property frag args msg (item-description)))
          ((equal? verb :hold) (item-handle-hold frag args msg))
          ((equal? verb :set-parent) (item-handle-set-parent frag args msg))
          ((equal? verb :put) (item-handle-put frag args msg))
          ((equal? verb :take) (item-handle-take frag args msg))
          ((equal? verb :recycle) (item-handle-recycle frag args msg))
          ((equal? verb :roll-call-child) (item-handle-roll-call frag args msg))
          ((equal? verb :phone-home) (item-handle-phone-home frag args msg))
          ((equal? verb :report-parent) (item-handle-report-parent frag args msg))
          ((and (symbol? verb)
                (member-string? (symbol->string verb)
                                '(":owner" ":owner?" ":claim" ":prop" ":behaviour"
                                  ":set-recovery-secret" ":ctx" ":children?")))
           (item-reply-bad-verb msg frag verb))
          (else #f))))

; ── Class verbs ───────────────────────────────────────────────────────────

(define (next-item-seq)
  (let ((current (get-prop "item-seq")))
    (let ((n (+ 1 (if (number? current) current 0))))
      (set-prop! "item-seq" n)
      n)))

(define (fresh-item-fragment)
  (string-append (faucet-prefix)
                 (number->string (next-item-seq))
                 "-"
                 (random-fragment-hex)))

(define (mint! args msg)
  (cond ((not (null? args))
         (reply-error msg "usage: :mint"))
        ((not (or (not (owner)) (owner-caller? msg)))
         (reply-error msg "only faucet owner may mint"))
        ((not (non-empty-string? (faucet-prefix)))
         (reply-error msg "faucet prefix is not configured; set :prop prefix <prefix>"))
        (else
         (let* ((frag (fresh-item-fragment))
                (requester (canonical-actor (msg-from msg)))
                (rec (make-map
                       "parent" ""
                       "pending-parent" requester
                       "here" (node-here)
                       "parent-ctx" (make-map))))
           (set-item-record! frag rec)
           (item-send! frag requester (list :parent (item-ctx-for-parent frag requester)))
           (reply-ok-with msg (item-url frag))))))

(define (items-ctx-map)
  (let loop ((entries (map->alist (items-map))) (acc (make-map)))
    (if (null? entries)
        acc
        (let ((frag (car (car entries))))
          (loop (cdr entries)
                (map-set acc (item-url frag) (item-ctx-for-parent frag (item-parent frag))))))))

; A lost item keeps its placement record here even when its recorded parent
; no longer has it in `children` (e.g. an interrupted transfer or a parent
; recreated without it). The class-level phone-home repairs every item's
; handshake as well as its own, so each item re-announces or re-proposes to
; its recorded target and the authoritative parent re-admits it.
(define (repair-all-item-handshakes!)
  (let loop ((entries (map->alist (items-map))))
    (if (null? entries)
        #f
        (begin
          (item-repair-parent-handshake! (car (car entries)))
          (loop (cdr entries))))))

(define (handle-faucet-phone-home! args msg)
  (cond ((not (null? args))
         (reply-error msg "usage: :phone-home"))
        (else
         (begin
           (node-repair-parent-handshake!)
           (repair-all-item-handshakes!)
           (reply-ok msg)))))

(set-cmd-method! :mint mint!)

(set-internal-rpc-method! :phone-home handle-faucet-phone-home!)

(set-rpc-method! :items?
  (lambda (args msg)
    (reply-ok-with msg (items-ctx-map))))

(set-rpc-method! :prefix?
  (lambda (args msg)
    (reply-ok-with msg (faucet-prefix))))

; ── Dispatch ──────────────────────────────────────────────────────────────
; Class messages use the inherited actor/node/thing method table. Item
; messages are routed by the target fragment to the per-item handlers above.

(define (faucet-dispatch-class msg)
  (let* ((term (msg-content msg))
         (verb (verb-of term))
         (args (args-of term))
         (fn (find-method verb)))
    (if fn
        (fn args msg)
        (if *default-method*
            (*default-method* verb args msg)
            #f))))

(define (on-message msg)
  (begin-ctx-prop-changes!)
  (before-dispatch! msg)
  (let ((frag (faucet-item-target msg)))
    (if frag
        (handle-faucet-item frag msg)
        (faucet-dispatch-class msg)))
  (flush-ctx-prop-changes!)
  #f)

; ── Lifecycle ─────────────────────────────────────────────────────────────

; A fresh load clears interrupted move targets and re-announces each item to
; its committed parent, mirroring node-start-handshake! for the host itself.
(define (item-reannounce-all!)
  (let loop ((entries (map->alist (items-map))))
    (if (null? entries)
        #f
        (let* ((frag (car (car entries)))
               (rec (cdr (car entries))))
          (if (map? rec)
              (let* ((stored (map-set rec "pending-parent" ""))
                     (parent (item-text-field stored "parent"))
                     (target (if (non-empty-string? parent) (canonical-actor parent) "")))
                (set-item-record! frag stored)
                (if (non-empty-string? target)
                    (item-send! frag target (list :parent (item-ctx-for-parent frag target)))
                    #f))
              #f)
          (loop (cdr entries))))))

(define (item-announce-all-departures!)
  (let loop ((entries (map->alist (items-map))))
    (if (null? entries)
        #f
        (let* ((frag (car (car entries)))
               (parent (item-parent frag)))
          (if (non-empty-string? parent)
              (item-send! frag parent (list :parent (item-ctx-for-parent frag "")))
              #f)
          (loop (cdr entries))))))

(define (on-signal term)
  (cond ((equal? (verb-of term) :start)
         (begin
           (node-start-handshake!)
           (item-reannounce-all!)))
        ((equal? (verb-of term) :shutdown)
         (begin
           (item-announce-all-departures!)
           (ma-save-state!)))
        (else #f)))
