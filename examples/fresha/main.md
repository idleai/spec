# Fresha

- **Format** spec/product

## Product `product`

- **name** Fresha
- **purpose** Keep the appointment, its availability and the client's records consistent when a service booking changes.
- **scope** Follow a treatment from the venue’s available slots through checkout, staff calendar changes and any separate deposit refund.
- **people**
  - **client** The person booking, paying for or changing a treatment.
  - **scheduler** A team member who manages appointments, calendars and payment adjustments for a venue.
  - **administrator** The person assigning workspace roles and access.

## Features `features`

### Offer a time the business can deliver. `find-a-slot`

- **uses** `["secure-booking"]`

#### Find a time the venue can deliver, meet its payment requirements and secure the appointment. `arrange-a-treatment`

- **actor** client
- **steps**
  1. **find-available-time**
       - **use** find-available-time
       - **actor** scheduler
  2. **secure-booking**
       - **use** secure-booking
  3. **book-appointment**
       - **use** book-appointment

#### Book an available appointment. `book-appointment`

- **actor** client
- **when** A client has selected an online service at a business with open appointment times.
- **steps**
  1. **choose** Choose the service, professional if offered, and time.
  2. **confirm**
       - **intent** Confirm the appointment.
       - **perform** bookSlot
- **checks**
  - **book**
    - **expect** The client receives a booking confirmation identifying the appointment.
    - **basis** documented
  - **bookSlot-slot-taken**
    - **expect** Competing bookings cannot occupy the same slot.
    - **basis** proposed

#### Intersect service and staff availability. `find-available-time`

- **actor** scheduler
- **when** A service can start at 08:00 but its assigned professional's shift begins at 09:00. The location and resource are available.
- **steps**
  1. **service** View the service as an online client.
  2. **openings**
       - **intent** Inspect the earliest slot.
       - **perform** findOpenSlots
- **checks**
  - **availability**
    - **expect** No 08:00 slot is offered. The first possible start is 09:00 within the shared availability.
    - **basis** documented

#### Create an account and discover salons I can book. `join-as-client`

- **actor** client
- **steps**
  1. **start** Open the account form.
  2. **finish** Reach the venue discovery feed.

### Change bookings while preserving records and access. `manage-appointments`

#### Keep the same appointment's linked records. `move-appointment`

- **actor** scheduler
- **when** An existing appointment has attached notes and a completed form, and a new time is free at the same location.
- **steps**
  1. **move**
       - **intent** Reschedule the appointment to that time.
       - **perform** moveBooking
  2. **inspect**
       - **intent** Inspect the appointment at the new time.
       - **perform** readBooking
- **checks**
  - **reschedule**
    - **expect** The booking has the new time and the existing notes and forms still belong to it.
    - **basis** documented
  - **moveBooking-slot-taken**
    - **expect** A failed move preserves the original slot and linked records.
    - **basis** proposed

#### Free a canceled appointment slot. `cancel-appointment`

- **actor** scheduler
- **when** The business has a confirmed booking occupying a calendar slot.
- **steps**
  1. **cancel**
       - **intent** Cancel it from the calendar.
       - **perform** cancelBooking
  2. **calendar** Check the team calendar for the cancellation result.
  3. **history**
       - **intent** Check the calendar and appointment history.
       - **perform** readBooking
- **checks**
  - **cancel**
    - **expect** The slot is freed and the cancellation remains in the appointment list and the client's profile.
    - **basis** documented

#### Give named roles different access. `assign-team-access`

- **actor** administrator
- **when** Two team roles need different access to catalog management and payment settings.
- **steps**
  1. **configure**
       - **intent** Configure role permissions.
       - **perform** setRoleAccess
  2. **inspect**
       - **intent** Compare the areas available to each assigned team member.
       - **perform** roleAccess
- **checks**
  - **permission**
    - **expect** Access to managing the catalog and to payments is governed by the permissions assigned to each role.
    - **basis** documented

#### See the schedule across staff and open one appointment in context. `inspect-calendar`

- **actor** scheduler
- **steps**
  1. **start** Open the team calendar.
  2. **finish** Inspect an appointment in the week view.

#### Record a missed visit so the team can see what happened to that appointment. `mark-no-show`

- **actor** scheduler
- **steps**
  1. **start** Select a booked appointment.
  2. **finish** Read the calendar's no-show confirmation.

#### Choose a new time for an existing visit and find its updated appointment details. `change-my-visit`

- **actor** client
- **steps**
  1. **start** Open the appointment's rescheduling options.
  2. **finish** Read the appointment after confirming the new time.

#### Release a prepaid booking and track the separate refund status. `cancel-my-visit`

- **actor** client
- **steps**
  1. **start** Open the prepaid booking's cancellation terms.
  2. **finish** Read the canceled appointment and pending refund.

### Honor booking protection and deposit terms. `protect-payments`

#### Enforce appointment protection at checkout. `secure-booking`

- **actor** client
- **when** The business requires a card or upfront payment to secure an online appointment.
- **steps**
  1. **slot** Choose an eligible slot.
  2. **payment**
       - **intent** Inspect the final booking requirements.
       - **perform** bookingRequirements
- **checks**
  - **protect**
    - **expect** The client must supply the required payment or card details to secure the appointment.
    - **basis** documented

#### Limit the late cancellation charge. `price-late-cancellation`

- **actor** scheduler
- **when** A client agreed to a late cancellation fee under an appointment protection policy.
- **steps**
  1. **cancel** Cancel late.
  2. **fee**
       - **intent** Select the fee and inspect the charge amount.
       - **perform** cancellationCharge
- **checks**
  - **fee**
    - **expect** The amount the business may charge is bounded by the fee the client agreed to.
    - **basis** documented

#### Return a deposit while retaining the booking. `refund-deposit`

- **actor** scheduler
- **when** A scheduled appointment holds an upfront deposit.
- **steps**
  1. **refund**
       - **intent** Refund the deposit from the appointment's payment actions.
       - **perform** refundDeposit
  2. **reopen** Reopen the calendar.
- **checks**
  - **deposit**
    - **expect** The refund goes back to the original payment method and the appointment stays in the calendar.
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
