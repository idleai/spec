# Eventbrite

- **Format** spec/product

## Product `product`

- **name** Eventbrite
- **purpose** Help organizers issue and honor the right admissions and account for registrations and proceeds.
- **scope** Follow a dated ticket from publication through sale, admission and organizer payout. The attendee and organizer have different options for changing a registration.
- **people**
  - **organizer** The person publishing events, managing ticket inventory and deciding paid refund requests.
  - **attendee** The person registering, holding a ticket and requesting changes to an order.
  - **staff** The door team member who scans an issued ticket and handles a repeated scan.

## Features `features`

### Publish an event with the intended availability. `publish-events`

#### Set the event's public visibility. `publish-event`

- **actor** organizer
- **when** An organizer has a draft event with its details and tickets ready.
- **steps**
  1. **visibility** Choose public or private visibility.
  2. **publish**
       - **intent** Publish the event.
       - **perform** publishEvent
- **checks**
  - **publish**
    - **expect** A public event is discoverable through the directory. A private event is restricted to the configured link or password.
    - **basis** documented

#### Limit multi-date admissions. `allocate-ticket-capacity`

- **actor** organizer
- **when** A single event uses different ticket offerings for two dates.
- **steps**
  1. **types** Create a ticket type for each date.
  2. **set** Set the capacity for each date according to the available admissions.
  3. **capacity**
       - **intent** Read the remaining admissions for each dated ticket type.
       - **perform** remainingForDate
- **checks**
  - **capacity**
    - **expect** Ticket types distinguish the dates and capacity must reflect the tickets available across them.
    - **basis** documented

### Give attendees tickets and handle registration changes. `get-and-manage-tickets`

#### Register and retrieve an issued ticket. `buy-ticket`

- **actor** attendee
- **when** Tickets are on sale for an event in the attendee app.
- **steps**
  1. **choose** Select the ticket and enter registration details.
  2. **order**
       - **intent** Place the order and check the resulting order confirmation.
       - **perform** issueOrder
  3. **retrieve**
       - **use** retrieve-ticket
- **checks**
  - **buy**
    - **expect** The completed order's ticket can be retrieved from the attendee's Tickets area.
    - **basis** documented
  - **issueOrder-sold-out**
    - **expect** An exhausted date cannot issue another ticket.
    - **basis** proposed

#### Cancel a whole free registration. `cancel-free-order`

- **actor** attendee
- **when** A free event has not started and the attendee wants to release the entire order.
- **steps**
  1. **open** Open the order from Tickets.
  2. **cancel**
       - **intent** Choose Cancel Order and confirm.
       - **perform** cancelFreeOrder
- **checks**
  - **cancel**
    - **expect** The free registration is canceled before the event begins.
    - **basis** documented
  - **cancelFreeOrder-paid-order**
    - **expect** A paid order must follow the refund-request flow in this example.
    - **basis** proposed

#### Release one ticket from a multi-ticket free order. `release-one-ticket`

- **actor** attendee
- **when** A free order contains multiple tickets and the attendee wants to keep all but one.
- **steps**
  1. **options**
       - **intent** Inspect the cancellation choices.
       - **perform** singleTicketOptions
  2. **contact** Contact the organizer about the individual ticket.
- **checks**
  - **single**
    - **expect** Self-service cancellation applies to the whole order. The organizer handles the single-ticket request.
    - **basis** documented

#### Request a paid-ticket refund. `request-paid-refund`

- **actor** attendee
- **when** An attendee has a paid ticket and the event accepts requests under its refund policy.
- **steps**
  1. **request**
       - **intent** Open the order and submit a refund request.
       - **perform** requestRefund
  2. **decide**
       - **intent** Review and decide the outstanding refund request.
       - **actor** organizer
       - **perform** decideRefund
- **checks**
  - **refund**
    - **expect** The request goes to the organizer for a decision. Submitting the request does not itself complete the refund.
    - **basis** documented

#### Choose a location and interests so I can find events and follow organizers. `personalize-discovery`

- **actor** attendee
- **steps**
  1. **start** Open account setup from discovery.
  2. **finish** Reach the local discovery feed.

#### Sign in to get back to my tickets and account preferences. `sign-in`

- **actor** attendee
- **steps**
  1. **start** Open the signed-out account screen.
  2. **finish** Reach my signed-in profile.

#### Review the event details and organizer before choosing tickets. `inspect-event`

- **actor** attendee
- **steps**
  1. **start** Choose an event in Discover.
  2. **finish** Inspect the event and its ticket action.

#### Find an upcoming order and open the admission code for its ticket. `retrieve-ticket`

- **actor** attendee
- **steps**
  1. **start** Open the upcoming tickets list.
  2. **finish**
       - **intent** Read the ticket with its admission code.
       - **perform** retrieveTicket

#### Cancel an order from event management and see the order-list status. `cancel-as-organizer`

- **actor** organizer
- **steps**
  1. **start** Open the order in event management.
  2. **finish** Return to the order list and read its processing status.

### Control admission and settle proceeds. `admit-and-settle`

- **uses** `["publish-event", "buy-ticket", "retrieve-ticket"]`

#### Publish an event, let an attendee order and retrieve the ticket, then check it at the door. `run-admission`

- **actor** organizer
- **steps**
  1. **publish-event**
       - **use** publish-event
  2. **buy-ticket**
       - **use** buy-ticket
       - **actor** attendee
  3. **check-in-ticket**
       - **use** check-in-ticket
       - **actor** staff

#### Check in the ticket holder once and reject a repeated admission. `check-in-ticket`

- **actor** staff
- **steps**
  1. **admit**
       - **perform** scanTicket
       - **intent** Record the first scan of the issued ticket.
  2. **scan**
       - **intent** Scan the same ticket a second time.
       - **perform** scanTicket
       - **when** Someone presents the same ticket a second time.
- **checks**
  - **admit**
    - **expect** The organizer app displays an already-used error for the duplicate scan.
    - **basis** documented
    - **when** One ticket's QR code has already been checked in with the organizer app.
  - **scanTicket-already-used**
    - **expect** The same ticket cannot admit a second attendee.
    - **basis** proposed

#### Track a first paid event's settlement. `reconcile-payout`

- **actor** organizer
- **when** A new organizer uses the default payout schedule for their first paid event.
- **steps**
  1. **end** Complete the event.
  2. **bank**
       - **intent** Check when the payout is sent and when the bank receives it.
       - **perform** payoutStatus
- **checks**
  - **payout**
    - **expect** Eventbrite sends the default payout three business days after the event ends. Bank processing adds further time.
    - **basis** documented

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
