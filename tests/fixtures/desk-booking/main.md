# Daydesk

- **Format** spec/product

## Product `product`

- **name** Daydesk
- **purpose** Let coworkers share a small office without promising the same desk to two people.
- **scope** A desk is reserved for one office day. A member can hold several bookings.
- **people**
  - **member** A coworker who can book a desk and manage their own reservations.

## Features `features`

### Know that a desk will be available when I arrive. `reserve`

#### Choose a desk for a day and check the reservation on my phone. `book-desk`

- **actor** member
- **steps**
  1. **choose** Select a desk and an office date.
  2. **confirm**
       - **perform** reserveDesk
       - **intent** Confirm the desk and receive a booking reference.
  3. **verify**
       - **use** read-booking
       - **when** The booking succeeded.
- **checks**
  - **confirmed** The saved booking identifies the desk, date and member.
  - **conflict** A second booking for the same desk and day fails while the first is active.

#### Look up one of my bookings by its reference. `read-booking`

- **actor** member
- **steps**
  1. **open**
       - **perform** readBooking
- **checks**
  - **private** Only the owner can read a booking. Other members receive the same error as for an unknown reference.

### Make my desk available to a coworker when my plans change. `release`

- **uses** `["read-booking"]`

#### Release the desk and keep a record of my cancellation. `cancel-booking`

- **actor** member
- **when** I have a confirmed booking.
- **steps**
  1. **find**
       - **use** read-booking
  2. **cancel**
       - **perform** cancelBooking
  3. **verify**
       - **use** read-booking
- **checks**
  - **released** The original booking remains canceled when a coworker books the same desk and date.
  - **owner-only** Another member cannot cancel the booking or learn whether it exists.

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
