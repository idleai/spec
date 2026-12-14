# Booking.com

- **Format** spec/product

## Product `product`

- **name** Booking.com
- **purpose** Connect a traveler's selected accommodation and terms to a reservation the traveler and property can identify and manage.
- **scope** Follow a traveler from search and price disclosure through confirmation. Room, flight and rental-car changes have different terms and partner responsibilities.
- **people**
  - **traveler** The guest comparing accommodations, travel benefits and flight terms.
  - **integration** The Demand integration partner presenting prices and creating orders for travelers.
  - **property** The accommodation provider processing reservation messages and managing property opportunities.

## Features `features`

### Compare eligible stays and travel benefits. `compare-stays`

#### Search available accommodations for dates. `find-accommodation`

- **actor** traveler
- **when** A traveler knows a destination and check-in and check-out dates.
- **steps**
  1. **search**
       - **intent** Search for the destination and dates.
       - **perform** findRooms
  2. **inspect** Open an available property.
- **checks**
  - **discover**
    - **expect** The traveler can compare accommodation options that match the search and inspect a property before booking.
    - **basis** documented

#### Reach the second Genius level. `earn-genius-level`

- **actor** traveler
- **when** A Level 1 member has four completed qualifying bookings within two years.
- **steps**
  1. **book** Book a fifth eligible trip.
  2. **qualify**
       - **intent** Complete it and check loyalty status.
       - **perform** completeQualifyingStay
- **checks**
  - **genius**
    - **expect** Five completed bookings in the two-year window qualify for Level 2.
    - **basis** documented

#### Show the full amount payable for a room. `disclose-room-total`

- **actor** integration
- **when** A property rate has charges included in its display price and charges payable separately at the property.
- **steps**
  1. **search** Read the search price.
  2. **total**
       - **intent** Review the payable total at booking.
       - **perform** roomAmounts
- **checks**
  - **price**
    - **expect** The display price includes required charges and the booking total also reflects the applicable additional charges paid through or at the property.
    - **basis** documented

#### Find the benefits and requirements attached to my traveler loyalty level. `review-genius-benefits`

- **actor** traveler
- **steps**
  1. **start** Open Genius from the account menu.
  2. **finish** Inspect the benefits or search for eligible stays.

#### Determine whether my accommodation qualifies to participate in Genius. `inspect-partner-genius`

- **actor** property
- **steps**
  1. **start** Open opportunities for my property.
  2. **finish** Inspect partner eligibility and program details.

#### Sign in and review the Genius enrollment choices before searching for stays. `start-traveler-account`

- **actor** traveler
- **steps**
  1. **start** Choose a sign-in method.
  2. **finish** Reach the stays search form.

#### Inspect the travel card benefits and decide whether to begin an application. `explore-travel-card`

- **actor** traveler
- **steps**
  1. **start** Open the card benefits.
  2. **finish** Inspect the application's initial information requirements.

#### Discover flight routes and inspect the options for an itinerary. `find-flights`

- **actor** traveler
- **steps**
  1. **start** Explore routes or outbound flights.
  2. **finish** Inspect a route or continue with the chosen itinerary.

### Convert a selected offer into an identifiable reservation. `reserve-a-room`

- **uses** `["find-accommodation", "disclose-room-total"]`

#### Find an available property, review the total and terms and keep its reservation confirmation. `book-a-stay`

- **actor** traveler
- **steps**
  1. **find-accommodation**
       - **use** find-accommodation
  2. **disclose-room-total**
       - **use** disclose-room-total
       - **actor** integration
  3. **reserve**
       - **actor** integration
       - **use** preview-and-order

#### Confirm a selected room. `reserve-room`

- **actor** traveler
- **when** A traveler has selected a bookable room, reservation dates and payment conditions.
- **steps**
  1. **terms** Review the booking conditions.
  2. **confirm**
       - **intent** Confirm the booking.
       - **perform** confirmRoom
- **checks**
  - **book**
    - **expect** The traveler receives a booking confirmation identifying the reservation.
    - **basis** documented
  - **confirmRoom-unknown-token**
    - **expect** A room can only be confirmed from an issued preview in this integration example.
    - **basis** proposed

#### Keep preview and order creation distinct. `preview-and-order`

- **actor** integration
- **when** A partner has refreshed availability for a selected accommodation.
- **steps**
  1. **preview**
       - **intent** Preview the current price and cancellation terms.
       - **perform** previewOrder
  2. **before**
       - **perform** guestOrders
       - **intent** Verify that the preview did not create a reservation.
  3. **create**
       - **use** reserve-room
       - **actor** traveler
       - **intent** Confirm the room from the reviewed preview token.
  4. **after**
       - **perform** guestOrders
       - **intent** Find the resulting reservation for the traveler.
- **checks**
  - **quote**
    - **expect** The preview creates no reservation. A successful creation is required before displaying an order confirmation.
    - **basis** documented

### Handle changes under the applicable supplier rules. `manage-reservations`

#### Apply the accommodation's cancellation deadline. `price-stay-cancellation`

- **actor** traveler
- **when** A booked rate has a free cancellation cutoff and a penalty beyond that cutoff.
- **steps**
  1. **terms** Inspect the booked rate's terms.
  2. **cutoff**
       - **intent** Compare cancellation before and after the cutoff.
       - **perform** roomPenalty
- **checks**
  - **cancel**
    - **expect** The applicable room policy determines whether cancellation is free and what fee would be due.
    - **basis** documented

#### Apply the airline's flight cancellation rules. `check-flight-cancellation`

- **actor** traveler
- **when** The traveler has selected a flight and wants to check the cost of cancellation.
- **steps**
  1. **terms** Inspect the fare policy during booking.
  2. **retrieve**
       - **intent** Locate the policy again for the confirmed flight.
       - **perform** flightConditions
- **checks**
  - **flight**
    - **expect** The airline's terms govern cancellation and remain available from Manage Booking following confirmation.
    - **basis** documented

#### Acknowledge changed or canceled orders. `acknowledge-reservation-change`

- **actor** property
- **when** A property already processes reservations and a booked guest modifies or cancels a stay.
- **steps**
  1. **retrieve** Retrieve the changed or canceled reservation.
  2. **acknowledge**
       - **intent** Acknowledge that it was processed.
       - **perform** acknowledgeChange
- **checks**
  - **delivery**
    - **expect** The provider receives Booking.com's success acknowledgement for the modification or cancellation message.
    - **basis** documented

#### Review the refund for a car rental and confirm that the car booking was canceled. `cancel-rental-car`

- **actor** traveler
- **steps**
  1. **start** Open rental cancellation and inspect its refund terms.
  2. **finish** Read the canceled rental booking.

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
