# Expedia

- **Format** spec/product

## Product `product`

- **name** Expedia
- **purpose** Help travelers and travel partners commit to bookable trips on terms they can verify.
- **scope** Follow a saved stay into a priced itinerary. Lodging rates, airline fares, activity cancellations and post-travel rewards follow distinct rules.
- **people**
  - **traveler** The person selecting travel, saving options and managing an itinerary or its rewards.
  - **integration** A lodging distribution partner verifying a quoted rate before booking.
  - **property** The lodging partner controlling the rates and rooms it offers.
  - **system** Expedia scheduling a confirmation and applying posted rewards.

## Features `features`

### Plan a trip and choose suitable payment or fare terms. `plan-a-trip`

- **uses** `["read-confirmation"]`

#### Save a candidate, check how its rate will be collected and keep the booking confirmation. `book-a-priced-stay`

- **actor** traveler
- **steps**
  1. **save-stay**
       - **use** save-stay
  2. **choose-payment-timing**
       - **use** choose-payment-timing
  3. **read-confirmation**
       - **use** read-confirmation

#### Save a stay to a trip. `save-stay`

- **actor** traveler
- **when** A signed-in traveler is comparing accommodation for an upcoming trip.
- **steps**
  1. **save**
       - **intent** Save a property from search.
       - **perform** saveStay
  2. **planner**
       - **intent** Open the trip planner.
       - **perform** readTrip
- **checks**
  - **trips**
    - **expect** The saved property is available there for the traveler to revisit.
    - **basis** documented

#### Select how a stay is paid for. `choose-payment-timing`

- **actor** traveler
- **when** A property offers both Pay Now and Pay Later rates.
- **steps**
  1. **compare**
       - **intent** Review both choices.
       - **perform** collectionTerms
  2. **choose** Select the Pay Later rate.
- **checks**
  - **timing**
    - **expect** The traveler can see the rate and terms. The property normally collects payment in local currency at the stay or at the time disclosed during booking.
    - **basis** documented

#### Evaluate a separate flight fare. `check-booked-fare`

- **actor** traveler
- **when** A traveler is considering changing or canceling a ticket with an airline fare rule.
- **steps**
  1. **terms**
       - **intent** Open the booked flight's restrictions.
       - **perform** readFare
  2. **options** Check whether a change or cancellation is permitted.
- **checks**
  - **flight**
    - **expect** The airline's fare restrictions govern the available change or cancellation and associated charges.
    - **basis** documented

#### Enter Expedia with an account or reach the travel search form. `start-travel-account`

- **actor** traveler
- **steps**
  1. **start** Open the account introduction or sign-in form.
  2. **finish** Reach the home or stays search screen.

#### Compare the cabin, fare conditions and optional extras before flight checkout. `compare-flight-fares`

- **actor** traveler
- **steps**
  1. **start** Inspect an offered flight or fare.
  2. **finish** Review the flight before booking.

### Offer inventory at a current bookable price. `offer-inventory`

#### Handle a room price change before booking. `verify-room-price`

- **actor** integration
- **when** A partner has an available room rate and the price changes between search and the final check.
- **steps**
  1. **check**
       - **intent** Use the rate's Price Check link.
       - **perform** checkRate
  2. **review** Review the returned price before booking.
- **checks**
  - **reprice**
    - **expect** The partner receives the updated price for the traveler to review before proceeding with the booking link.
    - **basis** documented

#### Update sellable rooms and rates. `update-room-supply`

- **actor** property
- **when** A lodging partner needs to change the availability and price of a room date.
- **steps**
  1. **open** Open the property management app.
  2. **update**
       - **intent** Update availability and rates for the desired dates.
       - **perform** updateRate
- **checks**
  - **supply**
    - **expect** The partner can manage the property's sellable inventory and prices in Partner Central.
    - **basis** documented

### Manage a booked itinerary and its financial consequences. `manage-a-booking`

#### Read the reservation confirmation. `read-confirmation`

- **actor** traveler
- **steps**
  1. **book** Complete checkout.
  2. **queue**
       - **actor** system
       - **perform** queueConfirmation
       - **intent** Queue the confirmation for the supplied address after checkout succeeds.
  3. **confirmation** Open the booking confirmation.
- **checks**
  - **confirm**
    - **expect** Expedia sends the confirmation to that address with the travel service and its price.
    - **basis** documented
    - **when** A traveler has completed a stay booking and supplied a contact email address.

#### Price a cancellation before committing. `review-hotel-cancellation`

- **actor** traveler
- **when** A traveler has a hotel reservation whose provider permits cancellation for a fee.
- **steps**
  1. **open** Open the cancellation for the reservation.
  2. **charges**
       - **intent** Review the quoted fees before deciding whether to cancel.
       - **perform** priceCancellation
- **checks**
  - **cancel**
    - **expect** The property's cancellation terms apply, and any additional Expedia administration fee is disclosed before the traveler agrees.
    - **basis** documented

#### Convert pending loyalty earnings after travel. `settle-trip-rewards`

- **actor** traveler
- **when** An eligible booking has pending OneKeyCash before travel.
- **steps**
  1. **pending** Inspect available rewards before travel.
  2. **reconcile**
       - **intent** Move eligible pending earnings to available rewards after travel and provider reconciliation.
       - **perform** postEarnings
       - **actor** system
- **checks**
  - **rewards**
    - **expect** Pending rewards cannot be redeemed. They become available after completed travel and the applicable posting period.
    - **basis** documented

#### Look up an activity booking, inspect its supplier's rules and find the canceled activity. `cancel-activity`

- **actor** traveler
- **steps**
  1. **start** Look up the itinerary.
  2. **finish** Read the canceled activity and its support options.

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
