# Turo

- **Format** spec/product

## Product `product`

- **name** Turo
- **purpose** Help guests and hosts complete a car-sharing trip with clear terms and a verified handover.
- **scope** Follow a guest and host from vehicle selection and checkout to driver verification, changes and documenting the car after return.
- **people**
  - **guest** The primary driver looking for a car, agreeing to a trip and completing handover.
  - **host** The owner listing a vehicle, checking the driver and documenting its condition.

## Features `features`

### Match an eligible vehicle to a trip. `find-a-car`

#### Find cars at a pickup location. `find-pickup-car`

- **actor** guest
- **when** The guest wants a car at a particular airport or address for selected dates.
- **steps**
  1. **search** Search that location.
  2. **filter**
       - **intent** Apply the pickup option for cars at the location.
       - **perform** findPickupCars
- **checks**
  - **search**
    - **expect** The results distinguish cars at the specified pickup location from vehicles available nearby.
    - **basis** documented

#### Check US host and vehicle eligibility. `qualify-to-list`

- **actor** host
- **when** An owner wants to list a car on Turo in the US.
- **steps**
  1. **begin** Begin listing.
  2. **eligibility**
       - **intent** Check the host, vehicle and insurance requirements.
       - **perform** eligibility
- **checks**
  - **list**
    - **expect** Listing requires a Turo account, a host aged at least 21, an eligible vehicle and valid insurance.
    - **basis** documented

#### Register for a host orientation and keep my attendee link. `enroll-in-orientation`

- **actor** host
- **steps**
  1. **start** Open the pending listing's orientation requirement.
  2. **finish** Read the webinar registration confirmation.

#### See what the host orientation covers and when to attend. `inspect-orientation`

- **actor** host
- **steps**
  1. **start** Open the orientation requirement.
  2. **finish** Read the webinar agenda and details.

#### Manage a vehicle's delivery, guest instructions and outstanding inspection requirements. `manage-listing`

- **actor** host
- **steps**
  1. **start** Open my vehicle listing.
  2. **finish** Inspect its current safety and maintenance requirements.

### Agree on trip cost and changes. `agree-a-trip`

#### Review charges before booking a car. `book-car`

- **actor** guest
- **when** The guest has selected a car, dates and pickup location in the US.
- **steps**
  1. **checkout** Proceed to checkout.
  2. **charges**
       - **intent** Review the trip charges before booking.
       - **perform** tripCharges
- **checks**
  - **checkout**
    - **expect** The guest can see the charges for that trip before committing to the booking.
    - **basis** documented

#### Review the selected rate’s cancellation terms and see the refund outcome. `cancel-trip`

- **actor** guest
- **steps**
  1. **cancel** Open cancellation and review the terms for this trip.
  2. **refund**
       - **when** A standard refundable trip starts less than 24 hours after booking and the guest cancels within an hour.
       - **intent** Apply the short-notice full refund for this qualifying trip.
       - **perform** cancelRefundableTrip
  3. **result** Read the canceled trip and any stated refund.
- **checks**
  - **cancel**
    - **expect** The booking is canceled and qualifies for a full refund under the last-minute free cancellation rule.
    - **basis** documented
    - **when** A guest books a standard refundable trip less than 24 hours before the scheduled start.
  - **cancelRefundableTrip-outside-example-window**
    - **expect** The one-hour full-refund example routes other timings to the applicable rate policy.
    - **basis** proposed

#### Process a guest's trip extension. `extend-trip`

- **actor** guest
- **when** A guest wants to keep the car beyond the current end of the trip.
- **steps**
  1. **request** Submit the extension through the trip.
  2. **decision**
       - **intent** Inspect how the change is confirmed.
       - **perform** extendTrip
- **checks**
  - **extend**
    - **expect** Turo either automatically applies the change or routes it to the host for a decision.
    - **basis** documented

### Manage handover and trip accountability. `take-and-return-car`

- **uses** `["book-car"]`

#### Book a car, submit my driver documents and let the host verify them before handover. `hand-over-a-car`

- **actor** guest
- **steps**
  1. **book-car**
       - **use** book-car
  2. **verify-driver**
       - **use** verify-driver

#### Verify the primary driver before vehicle access. `verify-driver`

- **actor** guest
- **when** A trip is approaching, and Turo requires the host to confirm the primary driver's license.
- **steps**
  1. **upload**
       - **intent** Have the primary driver submit license and selfie.
       - **perform** submitDriverPhotos
  2. **verify**
       - **intent** Have the responsible party verify them before handing over the car.
       - **actor** host
       - **perform** verifyDriver
- **checks**
  - **checkin**
    - **expect** Vehicle access waits for license confirmation by Turo or the host.
    - **basis** documented
  - **verifyDriver-missing-photos**
    - **expect** Handover in this example requires both primary-driver photos and a verifier decision.
    - **basis** proposed

#### Report post-trip damage in time. `report-trip-damage`

- **actor** host
- **when** A host discovers vehicle damage following a completed trip.
- **steps**
  1. **document** Document the damage.
  2. **report**
       - **intent** Submit the report no later than 24 hours after trip end.
       - **perform** fileDamageReport
- **checks**
  - **damage**
    - **expect** The report meets the reporting deadline. A later report may be ineligible for reimbursement.
    - **basis** documented

#### Request a different return location. `change-return-location`

- **actor** guest
- **when** The guest wants to return the car at a different host-supported location from pickup.
- **steps**
  1. **inspect** Inspect pickup and return during booking.
  2. **request**
       - **intent** Request a location change after booking.
       - **perform** requestReturnPlace
- **checks**
  - **handover**
    - **expect** Different initial pickup and return locations cannot be chosen at checkout. After booking the guest may request a supported change through the trip.
    - **basis** documented
  - **requestReturnPlace-unsupported**
    - **expect** A return-location request identifies a location supported by the host.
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
