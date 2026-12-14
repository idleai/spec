# Airbnb Homes

- **Format** spec/product

## Product `product`

- **id** airbnb-homes
- **name** Airbnb Homes
- **revision** `3`
- **purpose** Help guests and hosts agree on a home, dates, guests and price, then carry that agreement through arrival, changes, checkout and reviews.
- **scope** Home stays, from the guest’s first search through host decisions and feedback. The worked cases use short US stays, Portland local time and a fully paid USD card booking.
- **people**
  - **guest** The person who chooses, books and pays for the stay.
  - **host** The person who offers the home, manages its calendar and responds to guests.
  - **traveler** An invited companion who needs the details of the booked stay.
  - **visitor** A person establishing an account before using guest features.
  - **system** The product acting on a deadline or recording a payment adjustment.

## Features `features`

### Choose a home that fits the party, dates and budget. Ask the host about details that affect the decision. `find-a-home`

#### Find a suitable home, settle a question with its host, and decide whether the price works. `choose-a-home`

- **actor** guest
- **steps**
  1. **find**
       - **use** find-home
  2. **ask**
       - **use** message-host
  3. **reply**
       - **actor** host
       - **perform** sendMessage
  4. **quote**
       - **use** price-stay

#### Find a home with the space and amenities our party needs for every night of the trip. `find-home`

- **actor** guest
- **steps**
  1. **criteria** Set the destination, dates and party size.
  2. **requirements** Select required amenities.
  3. **matches**
       - **intent** Inspect homes available for every requested night.
       - **perform** searchHomes
- **checks**
  - **filter** Exact matches cover the destination, every requested night, party size and required amenities. Identify suggested alternatives separately.
  - **documented-discover**
    - **when** A guest has a destination, travel dates and a party size.
    - **expect** The results use the selected trip criteria and offer filters to refine the stays.
    - **basis** documented

#### See what the nights, fees and taxes add up to before I commit. `price-stay`

- **actor** guest
- **steps**
  1. **select** Choose the home, dates and party.
  2. **breakdown**
       - **intent** Inspect nights, fees and taxes.
       - **perform** quoteStay
  3. **total** Read the total payable in the quoted currency.
- **checks**
  - **price** Before commitment, show the payable total and its breakdown in the quoted currency. The nights, fees and taxes sum to that total.

#### Ask the host a question about this home or stay and find their answer in the same conversation. `message-host`

- **actor** guest
- **steps**
  1. **context** Identify the listing, pending request or reservation.
  2. **open**
       - **intent** Open the conversation with the host.
       - **perform** openThread
  3. **compose** Prepare a message in that conversation.
  4. **sent**
       - **intent** See the sent message in the thread.
       - **perform** sendMessage
- **checks**
  - **inquiry** A signed-in guest can ask the host about a listing for specified dates and guests. An inquiry leaves the home unbooked.
  - **thread-context**
    - **expect** Messages stay in the conversation for the selected listing, pending request or confirmed stay and are visible to its participants.
    - **basis** proposed
  - **documented-contact**
    - **when** A signed-in guest has selected a listing and supplied dates and guests for a reservation-specific question.
    - **expect** The question goes to the host in an Airbnb conversation associated with that listing.
    - **basis** documented

#### Open an account so I can explore homes as a guest. `open-account`

- **actor** visitor
- **steps**
  1. **identify** Choose an account identifier.
  2. **details** Supply the information needed for a new account.
  3. **commitment** Review the community commitment.
  4. **explore** Reach the Explore feed.
- **service** identity

### Agree on the nights and price, and know when the guest can rely on a confirmed stay. `book-a-stay`

- **checks**
  - **decision**
    - **expect** The booking request distinguishes pending, accepted, declined, withdrawn and expired outcomes. In this card example a successful payment follows acceptance before the stay is relied on as confirmed.
    - **basis** proposed
- **uses** `["price-stay"]`

#### Request a stay, let the host respond, and see whether payment secured the nights. `book-with-a-host`

- **actor** guest
- **steps**
  1. **request**
       - **use** request-stay
  2. **decide**
       - **use** decide-request
       - **actor** host
  3. **recover**
       - **use** recover-payment
       - **when** Payment failed after host acceptance.
  4. **read**
       - **use** read-trip

#### Ask to book a home and find out whether I’m still waiting on a decision. `request-stay`

- **actor** guest
- **steps**
  1. **select** Select the home and stay details.
  2. **price** Review terms and price.
  3. **payment** Choose a payment method.
  4. **submit**
       - **intent** Review the booking and initiate the request.
       - **perform** requestStay
  5. **pending** Read the pending booking status.
- **when** The home requires a host decision.
- **checks**
  - **pending** Submitting a host-approval request leaves the booking pending until the host responds and payment succeeds.

#### Book an eligible home immediately at the price I reviewed. `instant-book`

- **actor** guest
- **steps**
  1. **eligible** Check the home and guest qualify.
  2. **terms**
       - **intent** Review the final quote.
       - **perform** quoteStay
  3. **pay**
       - **intent** Complete payment and required checks.
       - **perform** bookInstantly
  4. **confirmed** Read the confirmed stay.
- **when** The guest, home and stay meet the requirements for Instant Book.
- **checks**
  - **instant** An eligible Instant Book stay is confirmed at the quoted terms when payment and required checks succeed.
  - **documented-instant**
    - **when** An account with setup complete selects an Instant Book listing for a stay shorter than 31 nights.
    - **expect** The reservation is confirmed without waiting for the host to approve a request.
    - **basis** documented

#### Keep a night free for maintenance without closing it on another home’s calendar. `manage-calendar`

- **actor** host
- **steps**
  1. **choose** Select a listing and a local night.
  2. **block**
       - **intent** Close the night for maintenance.
       - **perform** blockNight
  3. **check** Verify the night’s availability on that listing.
- **checks**
  - **block** A manually blocked night prevents a stay spanning that night on that listing. The same date on another listing keeps its own availability.

#### Accept or decline a guest’s request while the nights are available. `decide-request`

- **actor** host
- **steps**
  1. **inspect** Read the pending request and deadline.
  2. **decide**
       - **intent** Accept or decline inside the response window.
       - **perform** decideBooking
       - **when** The host responds before the deadline.
  3. **expire**
       - **actor** system
       - **when** The initial response deadline passes without a decision.
       - **perform** expireRequest
  4. **status** Read the decision and whether payment secured the stay.
  5. **refund-prepayment**
       - **actor** system
       - **when** The unanswered request expired with a collected guest payment.
       - **intent** Return that payment to the original method.
       - **perform** refundExpiredRequest
- **checks**
  - **accept** Timely host acceptance and successful payment confirm the agreed dates and party.
  - **decline** If the host declines the pending request, it closes as declined.
  - **expire-request** An unanswered initial request expires at its 24-hour host-response deadline.
  - **documented-expiry**
    - **when** A guest has paid when submitting a request for a home that needs host approval.
    - **expect** The request expires and Airbnb refunds the original payment method.
    - **basis** documented

#### Withdraw my unanswered request when I decide on a different home. `withdraw-request`

- **actor** guest
- **steps**
  1. **inspect** Open the pending request.
  2. **withdraw**
       - **intent** Withdraw before host acceptance.
       - **perform** withdrawRequest
  3. **status** Read back the closed request.
- **checks**
  - **withdraw** The booking guest can withdraw an unanswered request before host acceptance.

#### Correct my payment while the dates are held and see whether the stay is confirmed. `recover-payment`

- **actor** guest
- **steps**
  1. **hold** Read the new payment deadline and held dates.
  2. **retry**
       - **intent** Update the payment method.
       - **perform** retryPayment
       - **when** The guest supplies a replacement during the payment window.
  3. **expire**
       - **actor** system
       - **when** The payment deadline passes without successful payment.
       - **perform** expirePayment
  4. **result** Read the confirmation or the released nights.
- **checks**
  - **hold** When the host accepts but payment fails, hold the nights for up to 24 hours from the payment failure.
  - **recover** Successful payment during the recovery window confirms the accepted stay.
  - **release** When the payment window expires, withdraw the unpaid request and release otherwise available nights.
  - **payment**
    - **expect** During payment recovery, a competing guest cannot take the held nights. Success confirms the stay. Expiry withdraws the request and releases otherwise bookable dates.
    - **basis** proposed
  - **documented-payment**
    - **when** An accepted booking request is awaiting updated guest payment information.
    - **expect** Airbnb withdraws the request and the previously blocked dates become available for other guests to request.
    - **basis** documented

### Change or cancel a reservation, understand the money involved, and get ready to arrive. `manage-a-stay`

- **uses** `["request-stay", "message-host"]`

#### Agree on new dates with the host and reconcile the price on the same reservation. `change-a-stay`

- **actor** guest
- **steps**
  1. **propose**
       - **use** propose-change
  2. **decide**
       - **use** decide-change
       - **actor** host
  3. **reconcile**
       - **use** reconcile-change
       - **when** The host accepts a change with a price difference.
  4. **read**
       - **use** read-trip
- **checks**
  - **terms**
    - **expect** Before approval, both parties can recover the original confirmed dates. Approval applies the proposed dates to the same stay. A declined proposal preserves the original terms.
    - **basis** proposed
  - **documented-change**
    - **when** A guest proposes new dates that change the price of an existing reservation.
    - **expect** The new dates apply to the reservation and the guest is charged or refunded the price difference.
    - **basis** documented

#### Ask to change the dates or guest count and see the price difference before sending the request. `propose-change`

- **actor** guest
- **steps**
  1. **current** Read the existing reservation.
  2. **edit** Edit dates or guest count.
  3. **compare**
       - **intent** Read the proposed terms and any price change.
       - **perform** quoteChange
  4. **send**
       - **intent** Submit the proposal to the host.
       - **perform** proposeChange
       - **actor** guest
  5. **return** Reopen the reservation to check its state.
- **checks**
  - **change-quote** Show the original and proposed totals before the booking guest sends a change for host approval.
  - **booker-only** Only the guest who booked the reservation can send a guest-side change.
  - **change-pending** While a date change awaits the host, the original reservation dates and price still apply. The initial booking’s 24-hour response deadline does not apply to this proposal.

#### Check the proposed dates against my calendar and tell the guest whether I can accommodate them. `decide-change`

- **actor** host
- **steps**
  1. **compare** Compare the proposed dates with the host calendar.
  2. **decision**
       - **intent** Accept or decline the requested change.
       - **perform** decideChange
  3. **itinerary** Read the binding dates on the original confirmation.
- **checks**
  - **amend** Host approval applies the revised dates to the same reservation.
  - **decline-change** If the host declines the change, the original dates and price still apply.

#### See the refund or extra charge that goes with the approved change. `reconcile-change`

- **actor** guest
- **steps**
  1. **difference** Compare old and accepted totals.
  2. **instruct**
       - **intent** Record the refund or additional charge against the change.
       - **perform** reconcileChange
       - **actor** system
  3. **audit**
       - **intent** Check the net amount for this stay after any retry.
       - **perform** readBalance
- **checks**
  - **settle** For a fully paid card booking, use the accepted total less the previous total. Refund a decrease to the original method or charge an increase under the supported card terms.
  - **reconcile-once**
    - **expect** Repeated processing of one accepted change produces one net adjustment for its signed price difference.
    - **basis** proposed
  - **net-error**
    - **expect** Absolute residual in US cents between the amount already paid plus signed adjustments and the accepted new total, per reservation
    - **metric**
      - **population** Fictional fully paid USD reservations with one accepted change and no other adjustments
      - **window** After the adjustment instruction for that change has been recorded
      - **unit** US cents
      - **compare** eq
      - **target** `0`
    - **basis** proposed

#### Read the booking status and the dates, party and price that apply now. `read-trip`

- **actor** guest
- **steps**
  1. **identify** Find the request or existing confirmation.
  2. **status**
       - **intent** Read its current state.
       - **perform** readBooking
  3. **terms** Check the home, dates, party and price that apply.
- **checks**
  - **booking-lookup**
    - **expect** Looking up a missing request or reservation returns a business failure.
    - **basis** proposed

#### See the refund I would receive before deciding whether to give up the stay. `cancel-stay`

- **actor** guest
- **steps**
  1. **open** Open cancellation from the reservation.
  2. **reason** Review the reason for canceling.
  3. **refund**
       - **intent** Inspect the refund under this reservation’s terms.
       - **perform** previewCancellation
  4. **confirm**
       - **intent** Choose whether to commit to cancellation.
       - **perform** cancelStay
  5. **result** Read the canceled reservation after confirmation.
- **checks**
  - **preview** Show the refund under this reservation’s terms before cancellation. Leaving the preview keeps the stay confirmed.
  - **cancel** Explicit guest confirmation cancels the stay and determines the refund under its applicable terms. A quote alone never records a completed transfer.
  - **documented-cancel**
    - **when** A home reservation has a fully refundable deadline and the guest cancels before that time.
    - **expect** The booking is canceled with no cancellation charge under that policy.
    - **basis** documented

#### Find the entry instructions for the home I was invited to, even if I arrive before the booker. `arrive`

- **actor** traveler
- **steps**
  1. **identify** Open the confirmed stay as a guest or invited traveler.
  2. **window** Check that the local release window has opened.
  3. **entry**
       - **intent** Read the host’s instructions for the booked home.
       - **perform** getArrival
- **checks**
  - **arrival** The booker and invited travelers can read supplied self-check-in instructions starting 48 hours before local check-in on a confirmed stay.
  - **arrival-window**
    - **expect** The detailed entry instructions are unavailable before the local release time.
    - **basis** proposed

#### Respond to a financial request about a stay. `resolve-money-request`

- **actor** guest
- **when** One party sends a monetary request to the other through the Resolution Center.
- **steps**
  1. **open** Open the notification.
  2. **respond**
       - **intent** Pay the requested amount, make a counteroffer or decline.
       - **perform** respondToMoneyRequest
- **checks**
  - **documented-resolution**
    - **when** One party sends a monetary request to the other through the Resolution Center.
    - **expect** The recipient can pay the requested sum, counter with another amount or decline.
    - **basis** documented

### Leave on the agreed terms and let the guest and host review their experience independently. `finish-a-stay`

#### Look up the current checkout time and the host’s instructions for leaving the home. `check-out`

- **actor** guest
- **steps**
  1. **date** Read the current checkout date and local time.
  2. **instructions**
       - **intent** Follow the host’s departure instructions.
       - **perform** getCheckout
- **checks**
  - **checkout** Show the checkout date and local time for the current reservation together with the host’s departure instructions.

#### Review the stay independently so the host and I can each describe our experience. `exchange-reviews`

- **actor** guest
- **steps**
  1. **eligible** Establish eligibility for the completed stay.
  2. **submit**
       - **intent** Submit an independent review.
       - **perform** submitReview
       - **actor** guest
  3. **host-review**
       - **intent** Independently describe the experience of hosting this guest.
       - **actor** host
       - **perform** submitReview
  4. **release**
       - **intent** Publish the submitted reviews when both parties have written or the window closes.
       - **perform** publishReviews
       - **actor** system
- **checks**
  - **blind** Keep the first eligible review private while the other party can still write independently during the 14-day window.
  - **publish** For a completed stay, publish eligible submitted reviews when both parties submit or the 14-day period ends, whichever happens first.
  - **ineligible** Neither party can review a stay canceled before the day of check-in.
  - **reviews**
    - **expect** A submitted review stays unpublished until the other eligible party submits or the 14-day review window closes, whichever happens first.
    - **basis** proposed

## Platforms `platforms`

- **web**
  - **file** web.yaml
  - **view_format** html
- **ios**
  - **file** ios.yaml
  - **view_format** swiftui

## Includes `includes`

- **model**
  - **file** model.yaml
- **examples**
  - **file** examples.yaml
