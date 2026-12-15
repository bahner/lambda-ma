; COSE passage.
; A passage is a top-level node with known endpoint rooms. It is NOT a child of
; any room: each room references it by DID-URL in its own `exits` state (local
; name -> passage DID-URL), and that local name is purely cosmetic. One passage
; means one lock, never one per player.

(define (owner) (get-prop "owner"))

; Endpoints are a dynamic list of room DID-URLs. A scalar string (an older
; storage shape) is one endpoint, never an empty list.
(define (stored-endpoints)
  (if (has-prop? "endpoints")
      (let ((value (get-prop "endpoints")))
        (cond ((null? value) '())
              ((pair? value) value)
              ((non-empty-string? value) (list value))
              (else '())))
      '()))

; Passages created before dynamic endpoints kept their two rooms in the scalar
; `entrance` and `exit` props. Fold those into `endpoints` so upgrading a
; runtime does not strand a passage with no far end.
(define (legacy-endpoints)
  (let loop ((values (list (get-prop "entrance") (get-prop "exit")))
             (acc '()))
    (cond ((null? values) (reverse acc))
          ((non-empty-string? (car values))
           (loop (cdr values) (cons (car values) acc)))
          (else (loop (cdr values) acc)))))

(define (endpoints)
  (let ((stored (stored-endpoints)))
    (if (and (null? stored) (not (has-prop? "endpoints")))
        (legacy-endpoints)
        stored)))

(register-ctx-props! (list "endpoints" "owner" "name" "nick" "description" "locked"))

(define (name)
  (let ((n (get-prop "name")))
    (if n n "A passage")))

(define (nick)
  (let ((n (get-prop "nick")))
    (if n n (name))))

(define (description)
  (let ((d (get-prop "description")))
    (if d d "A passage between rooms.")))

(define (locked?)
  (equal? (get-prop "locked") "true"))

(define (set-locked! value)
  (set-prop! "locked" (if value "true" "false"))
  (ma-save-state!))

(define (lock-secret)
  (get-prop "lock-secret"))

(define (set-lock-secret! secret)
  (if (non-empty-string? secret)
      (set-prop! "lock-secret" secret)
      #f)
  (ma-save-state!))

(define (owner-caller? msg)
  (let ((o (owner)))
    (and o (equal? o (msg-from msg)))))

(define (member-of-endpoints? rest room)
  (cond ((null? rest) #f)
        ((same-actor? (car rest) room) #t)
        (else (member-of-endpoints? (cdr rest) room))))

(define (member-endpoint? room)
  (member-of-endpoints? (endpoints) room))

; Writing the endpoint list consumes the legacy scalar props, so a later
; `:endpoint … remove` can never be undone by a stale `entrance`/`exit` value.
(define (set-endpoints! rooms)
  (begin
    (set-prop! "endpoints" rooms)
    (del-prop! "entrance")
    (del-prop! "exit")
    (ma-save-state!)))

(define (append-missing-endpoints rooms extra)
  (let loop ((rest extra) (acc rooms))
    (cond ((null? rest) acc)
          ((member-of-endpoints? acc (car rest)) (loop (cdr rest) acc))
          (else
           (loop (cdr rest)
                 (list-append acc (list (canonical-actor (car rest)))))))))

(define (migrate-legacy-endpoints!)
  (let ((legacy (legacy-endpoints)))
    (if (null? legacy)
        #f
        (set-endpoints! (append-missing-endpoints (stored-endpoints) legacy)))))

(define (add-endpoint! room)
  (if (member-endpoint? room)
      #f
      (set-endpoints! (list-append (endpoints) (list (canonical-actor room))))))

(define (remove-endpoint! room)
  (let loop ((rest (endpoints)) (acc '()))
    (cond ((null? rest) (set-endpoints! (reverse acc)))
          ((same-actor? (car rest) room) (loop (cdr rest) acc))
          (else (loop (cdr rest) (cons (car rest) acc))))))

(define (prop-caller-authorised? msg)
  (or (owner-caller? msg)
      (member-endpoint? (msg-from msg))))

(define (slot-prop key)
  (let ((value (get-prop (string-append key "_msg"))))
    (if (non-empty-string? value) value #f)))

(define (actor-label intent-p)
  (let ((nick (ctx-text intent-p "nick")))
    (cond ((non-empty-string? nick) nick)
          ((non-empty-string? (ctx-text intent-p "name")) (ctx-text intent-p "name"))
          (else (ctx-text intent-p "did")))))

; The short refusal text used by callers and by narration.
(define (nogo-text)
  (let ((t (get-prop "nogo_msg")))
    (if (non-empty-string? t) t "This is not the way.")))

(define (narration-texts intent-p)
  (let ((label (actor-label intent-p)))
    (make-map "leave" (let ((v (slot-prop "leave"))) (if v v "You leave."))
              "oleave" (let ((v (slot-prop "oleave"))) (if v v (string-append label " leaves.")))
              "arrive" (let ((v (slot-prop "arrive"))) (if v v "You arrive."))
              "oarrive" (let ((v (slot-prop "oarrive"))) (if v v (string-append label " arrives.")))
              "nogo" (let ((v (slot-prop "nogo"))) (if v v "This is not the way."))
              "onogo" (let ((v (slot-prop "onogo"))) (if v v "tries to leave but cannot.")))))

; Memory-only: one recovery record per traveller. The record is a delivery aid,
; never authority; it is replaced by the next intent from the same subject.
(define traversal-records (make-map))

(define (record-ref subject)
  (let ((record (if (non-empty-string? subject)
                    (map-ref traversal-records subject #f)
                    #f)))
    (if (map? record) record #f)))

(define (record-set! subject record)
  (set! traversal-records (map-set traversal-records subject record)))

(define (record-delete! subject)
  (set! traversal-records (map-delete traversal-records subject)))

(define (record-state record)
  (cond ((bytes? (map-ref record "commit" #f)) "committed")
        ((bytes? (map-ref record "redirect" #f)) "redirected")
        ((bytes? (map-ref record "approval" #f)) "pending")
        (else "sourced")))

(define (store-traversal! intent-bytes intent attestation-bytes user-bytes
                         location destination approval-bytes now)
  (let ((subject (ctx-text (statement-payload intent) "did")))
    (record-set! subject
      (make-map "intent" intent-bytes
                "attestation" (if (bytes? attestation-bytes) attestation-bytes #f)
                "user" (if (bytes? user-bytes) user-bytes #f)
                "location" location
                "destination" destination
                "approval" (if (bytes? approval-bytes) approval-bytes #f)
                "updatedAt" now
                "expiresAt" (+ now 60)))))

(define (other-endpoints source)
  (let loop ((rest (endpoints)) (acc '()))
    (cond ((null? rest) (reverse acc))
          ((same-actor? (car rest) source) (loop (cdr rest) acc))
          (else (loop (cdr rest) (cons (car rest) acc))))))

(define (select-destination source)
  (let ((others (other-endpoints source)))
    (if (null? others) #f (car others))))

(define (refuse-traverse! msg intent reason)
  (let* ((p (statement-payload intent))
         (did (ctx-text p "did"))
         (tid (ctx-text p "traverseId")))
    (if (non-empty-string? did)
        (begin
          (ma-send! (canonical-actor did) (list :narrate (nogo-text)))
          (ma-send! (canonical-actor did)
                    (list :error (make-map "traverseId" tid "reason" reason)))
          #f)
        #f)
    (reply-error msg reason)))

(define (build-approval-bytes destination attestation-bytes user-bytes intent-p now)
  (let* ((base (make-map "destination" destination
                         "checkedAt" now
                         "expiresAt" (+ now 30)
                         "nonce" (traversal-id)
                         "texts" (narration-texts intent-p))))
    (sign (if (bytes? user-bytes)
              (map-set base "user" user-bytes)
              (map-set base "attestation" attestation-bytes)))))

(define (approve-and-enter! intent-bytes intent attestation-bytes user-bytes location now)
  (let ((destination (select-destination location)))
    (if (not destination)
        #f
        (let ((approval-bytes
               (build-approval-bytes destination attestation-bytes user-bytes
                                     (statement-payload intent) now)))
          (store-traversal! intent-bytes intent attestation-bytes user-bytes
                            location destination approval-bytes now)
          (ma-send! (canonical-actor destination) (list :enter approval-bytes))
          #t))))

(define (handle-traverse! msg attestation-bytes)
  (let* ((attestation (traverse-attestation-statement attestation-bytes))
         (location (or (statement-text attestation "location") ""))
         (intent-bytes (statement-bytes attestation "intent"))
         (intent (proof-intent attestation))
         (ip (statement-payload intent))
         (now (traversal-now msg)))
    (cond ((not (map? attestation))
           (reply-error msg "invalid attestation"))
          ((not (equal? (statement-issuer attestation) (msg-from msg)))
           (reply-error msg "attestation must be signed by the sending room"))
          ((not (member-endpoint? location))
           (reply-error msg "source room is not a known endpoint"))
          ((not (map? intent))
           (reply-error msg "invalid traversal intent"))
          ((not (equal? (ctx-text ip "passage") (self)))
           (reply-error msg "intent passage is not this passage"))
          ((not (equal? (ctx-text ip "source") location))
           (reply-error msg "intent source is not the attestation location"))
          ((not (traversal-fresh? (map-ref ip "expiresAt" #f) now))
           (reply-error msg "intent has expired"))
          ((locked?)
           (refuse-traverse! msg intent "passage is locked"))
          (else
           (let ((house (traversal-house attestation)))
             (if (non-empty-string? house)
                 (begin
                   (store-traversal! intent-bytes intent attestation-bytes #f location #f #f now)
                   (ma-send! (canonical-actor house)
                             (list :traverse-ctx attestation-bytes))
                   (reply-ok msg))
                 (if (approve-and-enter! intent-bytes intent attestation-bytes #f location now)
                     (reply-ok msg)
                     (refuse-traverse! msg intent "no destination endpoint"))))))))

(set-cmd-method! :traverse
  (lambda (args msg)
    (let ((payload (if (null? args) #f (car args))))
      (cond ((not (bytes? payload))
             (reply-error msg "traverse requires a signed statement"))
            ((map? (traverse-attestation-statement payload))
             (handle-traverse! msg payload))
            ((map? (traverse-intent-statement payload))
             (handle-direct-intent! msg payload))
            (else
             (reply-error msg "invalid traversal statement"))))))

(define (handle-direct-intent! msg intent-bytes)
  (let* ((intent (traverse-intent-statement intent-bytes))
         (p (statement-payload intent))
         (did (ctx-text p "did"))
         (now (traversal-now msg))
         (house (traverse-house)))
    (cond ((not (map? intent))
           (reply-error msg "invalid traversal intent"))
          ((not (equal? (statement-issuer intent) did))
           (reply-error msg "intent must be signed by the traveller"))
          ((not (equal? (msg-from msg) did))
           (reply-error msg "intent did must match the traveller"))
          ((not (equal? (ctx-text p "passage") (self)))
           (reply-error msg "intent passage is not this passage"))
          ((not (traversal-fresh? (map-ref p "expiresAt" #f) now))
           (reply-error msg "intent has expired"))
          ((not (non-empty-string? house))
           (reply-error msg "a direct intent requires a house"))
          ((locked?)
           (refuse-traverse! msg intent "passage is locked"))
          (else
           (begin
             (store-traversal! intent-bytes intent #f #f "" #f #f now)
             (ma-send! (canonical-actor house) (list :traverse-ctx intent-bytes))
             (reply-ok msg))))))

(define (handle-user-ctx! msg payload)
  (let* ((user (traverse-user-ctx-statement payload))
         (intent-bytes (statement-bytes user "intent"))
         (intent (proof-intent user))
         (ip (statement-payload intent))
         (subject (or (statement-text user "subject") ""))
         (location (or (statement-text user "location") ""))
         (record (record-ref subject))
         (attestation-bytes (if (map? record) (map-ref record "attestation" #f) #f))
         (attestation (if (bytes? attestation-bytes)
                          (traverse-attestation-statement attestation-bytes)
                          #f))
         (house (traversal-house attestation))
         (now (traversal-now msg)))
    (cond ((not (map? user)) #f)
          ((not (map? intent)) #f)
          ((not (equal? (statement-issuer user) house)) #f)
          ((not (equal? subject (ctx-text ip "did"))) #f)
          ((not (equal? (ctx-text ip "passage") (self))) #f)
          ((not (member-endpoint? location))
           (refuse-traverse! msg intent "house location is not a known endpoint"))
          ((not (traversal-fresh? (statement-int user "expiresAt") now))
           (refuse-traverse! msg intent "house user ctx has expired"))
          ((not (record-ref subject)) #f)
          (else
           (approve-and-enter! intent-bytes intent #f payload location now)))))

(define (narrate-traversal! subject approval-bytes record destination)
  (let* ((approval (traverse-approval-statement approval-bytes))
         (p (statement-payload approval))
         (texts (if (map? p) (map-ref p "texts" #f) #f)))
    (if (map? texts)
        (begin
          (let ((oarrive (ctx-text texts "oarrive")))
            (if (non-empty-string? oarrive)
                (ma-send! (canonical-actor destination)
                          (list :narrate oarrive approval-bytes))
                #f))
          (let ((oleave (ctx-text texts "oleave")))
            (if (non-empty-string? oleave)
                (ma-send! (canonical-actor (ctx-text record "location"))
                          (list :narrate oleave approval-bytes))
                #f))
          (let ((arrive (ctx-text texts "arrive")))
            (if (non-empty-string? arrive)
                (ma-send! (canonical-actor subject) (list :narrate arrive))
                #f)))
        #f)))

(define (handle-commit! msg payload)
  (let* ((commit (traverse-commit-statement payload))
         (cp (statement-payload commit))
         (approval-bytes (statement-bytes commit "approval"))
         (approval (if (bytes? approval-bytes)
                       (traverse-approval-statement approval-bytes)
                       #f))
         (proof (approval-proof approval))
         (intent-bytes (statement-bytes proof "intent"))
         (intent (proof-intent proof))
         (ip (statement-payload intent))
         (subject (statement-text intent "did"))
         (commit-ctx (statement-map commit "ctx"))
         (committing-room (statement-issuer commit))
         (record (record-ref subject))
         (record-redirect (if (map? record) (map-ref record "redirect" #f) #f))
         (redirect (if (bytes? record-redirect)
                       (traverse-redirect-statement record-redirect)
                       #f))
         (rpp (statement-payload redirect)))
    (cond ((not (map? commit)) #f)
          ((not (map? approval)) #f)
          ((not (map? intent)) #f)
          ((not (map? record)) #f)
          ((not (equal? (map-ref record "intent") intent-bytes)) #f)
          ((not (equal? (statement-issuer approval) (self))) #f)
          ((not (equal? (statement-text approval "destination") (ctx-text record "destination"))) #f)
          ((and (not (bytes? record-redirect))
                (bytes? (map-ref cp "redirect" #f))) #f)
          ((and (not (bytes? record-redirect))
                (not (equal? (statement-text approval "destination") committing-room))) #f)
          ((and (bytes? record-redirect)
                (or (not (equal? record-redirect (map-ref cp "redirect" #f)))
                    (not (map? redirect))
                    (not (equal? (statement-issuer redirect)
                                 (statement-text approval "destination")))
                    (not (equal? (ctx-text rpp "destination") committing-room))
                    (not (equal? (map-ref rpp "approval" #f) approval-bytes)))) #f)
          ((not (equal? (ctx-text ip "passage") (self))) #f)
          ((not (equal? (ctx-text commit-ctx "parent") committing-room)) #f)
          ((not (equal? (ctx-text commit-ctx "actor") subject)) #f)
          (else
           (let ((repeat (equal? (map-ref cp "repeat" #f) #t)))
             (ma-send! (canonical-actor (ctx-text record "location"))
                       (list :leave approval-bytes))
             (ma-send! (canonical-actor subject)
                       (list :child commit-ctx payload))
             (if repeat
                 #f
                 (narrate-traversal! subject approval-bytes record committing-room))
             (record-set! subject
                          (map-set (map-set record "commit" payload)
                                   "state" "committed"))
             #t)))))

(define (handle-redirect! msg payload)
  (let* ((redirect (traverse-redirect-statement payload))
         (approval-bytes (statement-bytes redirect "approval"))
         (approval (if (bytes? approval-bytes)
                       (traverse-approval-statement approval-bytes)
                       #f))
         (proof (approval-proof approval))
         (intent (proof-intent proof))
         (subject (statement-text intent "did"))
         (record (record-ref subject))
         (target (or (statement-text redirect "destination") ""))
         (now (traversal-now msg)))
    (cond ((not (map? redirect)) #f)
          ((not (map? approval)) #f)
          ((not (map? record)) #f)
          ((not (equal? (statement-issuer redirect) (ctx-text record "destination"))) #f)
          ((not (equal? approval-bytes (map-ref record "approval"))) #f)
          ((or (not (is-did-url? target))
               (same-actor? target (ctx-text record "destination"))
               (same-actor? target (ctx-text record "location"))) #f)
          ((not (traversal-fresh? (statement-int redirect "expiresAt") now)) #f)
          ((bytes? (map-ref record "redirect")) #f)
          (else
           (record-set! subject
                        (map-set (map-set record "redirect" payload)
                                 "state" "redirected"))
           (ma-send! (canonical-actor target)
                     (list :enter approval-bytes payload))
           #t))))

(set-meta-method! :ok
  (lambda (args msg)
    (let ((payload (if (null? args) #f (car args))))
      (cond ((and (bytes? payload) (map? (traverse-commit-statement payload)))
             (handle-commit! msg payload))
            ((and (bytes? payload) (map? (traverse-user-ctx-statement payload)))
             (handle-user-ctx! msg payload))
            (else #f)))))

(set-meta-method! :redirect
  (lambda (args msg)
    (let ((payload (if (null? args) #f (car args))))
      (if (and (bytes? payload) (map? (traverse-redirect-statement payload)))
          (handle-redirect! msg payload)
          #f))))

(set-meta-method! :error
  (lambda (args msg)
    (let ((payload (if (null? args) #f (car args))))
      (if (and (map? payload) (non-empty-string? (ctx-text payload "traverseId")))
          (let ((tid (ctx-text payload "traverseId"))
                (reason (ctx-text payload "reason")))
            (let loop ((entries (map->alist traversal-records)))
              (if (null? entries)
                  #f
                  (let* ((subject (car (car entries)))
                         (record (cdr (car entries)))
                         (intent (traverse-intent-statement
                                   (map-ref record "intent" #f))))
                    (if (and (map? intent)
                             (equal? (ctx-text (statement-payload intent) "traverseId") tid))
                        (ma-send! (canonical-actor subject)
                                  (list :error (make-map "traverseId" tid "reason" reason)))
                        (loop (cdr entries)))))))
          #f))))

(set-rpc-method! :endpoint
  (lambda (args msg)
    (let ((room (if (null? args) #f (car args)))
          (remove (and (pair? args) (pair? (cdr args))
                       (equal? (car (cdr args)) "remove"))))
      (cond ((not (and (is-did-url? room) (same-actor? (msg-from msg) room)))
             (reply-error msg "only the room itself may register an endpoint"))
            (remove
             (begin (remove-endpoint! room) (reply-ok msg)))
            (else
             (begin (add-endpoint! room) (reply-ok msg)))))))

(set-rpc-method! :ends?
  (lambda (args msg)
    (reply-ok-with msg (endpoints))))

(set-rpc-method! :traversal?
  (lambda (args msg)
    (let ((record (record-ref (msg-from msg))))
      (cond ((not (map? record))
             (reply-error msg "none"))
            ((and (number? (map-ref record "expiresAt" #f))
                  (not (traversal-fresh? (map-ref record "expiresAt" #f)
                                         (traversal-now msg))))
             (record-delete! (msg-from msg))
             (reply-error msg "expired"))
            (else
             (reply-ok-with msg (map-set record "state" (record-state record))))))))

(set-rpc-method! :resume
  (lambda (args msg)
    (let ((record (record-ref (msg-from msg))))
      (cond ((not (map? record))
             (reply-error msg "none"))
            ((bytes? (map-ref record "commit" #f))
             (let* ((commit (map-ref record "commit"))
                    (cp (statement-payload (traverse-commit-statement commit)))
                    (ctx (if (map? cp) (map-ref cp "ctx" #f) #f)))
               (ma-send! (canonical-actor (msg-from msg))
                         (list :child ctx commit))
               (reply-ok-with msg record)))
            ((bytes? (map-ref record "redirect" #f))
             (let* ((redirect (map-ref record "redirect"))
                    (rp (statement-payload (traverse-redirect-statement redirect))))
               (ma-send! (canonical-actor (ctx-text rp "destination"))
                         (list :enter (map-ref record "approval") redirect))
               (reply-ok-with msg record)))
            ((bytes? (map-ref record "approval" #f))
             (ma-send! (canonical-actor (ctx-text record "destination"))
                       (list :enter (map-ref record "approval")))
             (reply-ok-with msg record))
            (else
             (reply-error msg "no usable traversal step"))))))

(define (lock-authorised? msg)
  (prop-caller-authorised? msg))

(define (global-key)
  (let ((k (ma-get-config-key "global_key")))
    (if (non-empty-string? k) k #f)))

(set-rpc-method! :locked?
  (lambda (args msg)
    (reply-ok-with msg (if (locked?) "true" "false"))))

(define message-slots
  (make-map "leave"   "leave_msg"
            "oleave"  "oleave_msg"
            "arrive"  "arrive_msg"
            "oarrive" "oarrive_msg"
            "nogo"    "nogo_msg"
            "onogo"   "onogo_msg"))

(set-rpc-method! :message
  (lambda (args msg)
    (let ((slot (if (null? args) #f (car args)))
          (text (join-words (if (or (null? args) (null? (cdr args)))
                                '()
                                (cdr args)))))
      (cond ((not (prop-caller-authorised? msg))
             (reply-error msg "only this passage's owner or an endpoint may set its messages"))
            ((not (and (non-empty-string? slot) (map-has-key? message-slots slot)))
             (reply-error msg "unknown message slot; use leave, oleave, arrive, oarrive, nogo, or onogo"))
            (else
             (set-prop! (map-ref message-slots slot #f) text)
             (ma-save-state!)
             (reply-ok-with msg slot))))))

(set-rpc-method! :lock
  (lambda (args msg)
    (if (not (lock-authorised? msg))
        (reply-error msg "only this passage's owner or an endpoint may lock it")
        (begin
          (if (null? args) #f (set-lock-secret! (join-words args)))
          (set-locked! #t)
          (reply-ok-with msg "locked")))))

(set-rpc-method! :unlock
  (lambda (args msg)
    (let ((secret (if (null? args) #f (join-words args))))
      (cond ((and secret (equal? secret (lock-secret)))
             (set-locked! #f)
             (reply-ok-with msg "unlocked"))
            ((and secret (global-key) (equal? secret (global-key)))
             (set-locked! #f)
             (reply-ok-with msg "unlocked"))
            (else
             (reply-error msg "present the lock secret or the runtime global key"))))))

(set-cmd-method! :fill
  (lambda (args msg)
    (let ((request (if (null? args) #f (car args))))
      (cond ((not (bytes? request))
             (reply-error msg "fill requires a signed request"))
            (else
             (let* ((req (signed-statement request))
                    (rp (statement-payload req))
                    (now (traversal-now msg)))
               (cond ((not (map? req))
                      (reply-error msg "invalid fill request"))
                     ((not (equal? (statement-issuer req) (msg-from msg)))
                      (reply-error msg "fill request must be signed by the sender"))
                     ((not (equal? (ctx-text rp "fill") "passage"))
                      (reply-error msg "not a passage fill request"))
                     ((not (equal? (ctx-text rp "passage") (self)))
                      (reply-error msg "fill request names another passage"))
                     ((not (or (owner-caller? msg) (member-endpoint? (msg-from msg))))
                      (reply-error msg "fill requires the owner or an initial endpoint"))
                     ((not (traversal-fresh? (map-ref rp "expiresAt" #f) now))
                      (reply-error msg "fill request has expired"))
                     (else
                      (let ((broadcast
                             (sign (make-map "fill" "passage"
                                             "passage" (self)
                                             "request" request
                                             "checkedAt" now
                                             "expiresAt" (+ now 30)))))
                        (let loop ((rooms (endpoints)))
                          (if (null? rooms)
                              #f
                              (begin
                                (ma-send! (canonical-actor (car rooms))
                                          (list :fill broadcast))
                                (loop (cdr rooms)))))
                        (ma-end))))))))))
(define (about-text)
  (string-append
    (name) "\n"
    (description) "\n"
    "endpoints: " (let loop ((rooms (endpoints)) (acc ""))
                    (if (null? rooms) acc
                        (loop (cdr rooms)
                              (string-append acc
                                             (if (equal? acc "") "" ", ")
                                             (canonical-actor (car rooms))))))
    "\n"
    "owner: " (if (owner) (owner) "(none)") "\n"
    "locked: " (if (locked?) "true" "false")))

(set-rpc-method! :about
  (lambda (args msg) (reply-ok-with msg (about-text))))

(set-rpc-method! :look
  (lambda (args msg) (reply-ok-with msg (about-text))))

(set-rpc-method! :where?
  (lambda (args msg)
    (reply-ok-with msg (if (null? (endpoints)) "(none)" (canonical-actor (car (endpoints)))))))

(set-rpc-method! :owner
  (lambda (args msg)
    (reply-ok-with msg (if (owner) (owner) "(none)"))))

(set-rpc-method! :owner?
  (lambda (args msg)
    (if (null? args)
        (reply-ok-with msg (string-append "Owner: " (if (owner) (owner) "(none)")))
        (begin
          (ma-send! (canonical-actor (car args))
                    (list :print (string-append "Owner: " (if (owner) (owner) "(none)"))))
          (reply-ok msg)))))

; Optional convenience: the other endpoint relative to a named room.
(set-rpc-method! :to?
  (lambda (args msg)
    (let ((from (if (null? args) #f (car args))))
      (reply-ok-with msg
        (if from
            (let ((others (other-endpoints from)))
              (if (null? others) "(none)" (canonical-actor (car others))))
            "(none)")))))

(define (node-protocol) "/ma/passage/0.0.1")
(define (node-kind) "passage")
(define (node-name) (name))
(define (node-nick) (nick))
(define (node-description) (description))

(define (extend-node-ctx ctx)
  (map-set (map-set ctx "endpoints" (endpoints))
           "locked" (if (locked?) "true" "false")))

; Lifecycle: fold any pre-dynamic endpoint state into `endpoints` on load.
; The migration persists its own result and is a no-op for current passages.
(define (on-signal term)
  (cond ((or (equal? (verb-of term) :init)
             (equal? (verb-of term) :start))
         (migrate-legacy-endpoints!))
        ((equal? (verb-of term) :shutdown)
         (ma-save-state!))
        (else #f)))
