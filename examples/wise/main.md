# Wise

- **Format** spec/product

## Product `product`

- **name** Wise
- **purpose** Help people move money on understandable terms and know what happens when timing, funding or eligibility changes.
- **scope** Follow money from recipient and currency selection through funding and delivery. The options for changing a transfer depend on its current status.
- **people**
  - **sender** The account holder who pays for a transfer and tracks it through delivery.
  - **recipient** The beneficiary who can contact their receiving bank about returning a delivered payment.
  - **payer** A US payer using the receiving account's domestic USD details.
  - **business** The account representative who supplies the business details for a new account.

## Features `features`

### Set up eligible sending and receiving arrangements. `prepare-a-transfer`

#### Set a recipient and transfer amount. `prepare-transfer`

- **actor** sender
- **when** A sender has a funded route and a known recipient.
- **steps**
  1. **recipient** Choose the recipient.
  2. **amount**
       - **intent** Set the sending or receiving amount and choose currencies.
       - **perform** previewTransfer
- **checks**
  - **send**
    - **expect** The sender can review the proposed transfer for that recipient, amount and currency before paying.
    - **basis** documented

#### Supply acceptable proof of address. `verify-address`

- **actor** sender
- **when** Wise requests address verification for the account.
- **steps**
  1. **upload** Upload a clear qualifying document.
  2. **compare**
       - **intent** Check the name and address against the profile.
       - **perform** checkAddressProof
- **checks**
  - **address**
    - **expect** The document must show the account holder's full name and the same home address recorded on the account.
    - **basis** documented

#### Receive a domestic USD payment. `receive-domestic-usd`

- **actor** sender
- **when** The account holder has USD account details and a US payer wants to send a domestic ACH payment.
- **steps**
  1. **details**
       - **intent** Open the USD account details.
       - **perform** domesticUsdDetails
  2. **share** Give the payer the domestic account and routing details.
  3. **pay**
       - **actor** payer
       - **intent** Use the supplied domestic details for an eligible ACH credit.
- **checks**
  - **receive**
    - **expect** The payer can use those details for an eligible domestic ACH credit.
    - **basis** documented

#### Open Wise and find the sign-in and registration choices. `open-wise`

- **actor** sender
- **steps**
  1. **start** Open the app.
  2. **finish** Find the available account entry choices.

#### Provide the business details needed to open its separate account. `open-business-account`

- **actor** business
- **steps**
  1. **start** Choose to open a business account.
  2. **finish** Reach its balance and transaction view.

#### Verify the phone number used to protect a new account. `verify-phone`

- **actor** sender
- **steps**
  1. **start** Enter the phone verification step.
  2. **finish** Continue to password setup.

#### Find a recipient by identifier and keep it in my recipient list. `save-recipient`

- **actor** sender
- **steps**
  1. **start** Open the recipients directory.
  2. **finish** Inspect the saved recipient.

### Apply the right rate and funding conditions. `price-and-fund`

#### Handle an expired guaranteed rate. `handle-expired-rate`

- **actor** sender
- **when** A non-ACH transfer has a guaranteed rate with a displayed deadline and the full payment arrives late.
- **steps**
  1. **deadline** Compare the deadline with receipt of funds.
  2. **rate**
       - **intent** Check the rate used for conversion.
       - **perform** chooseRate
- **checks**
  - **quote**
    - **expect** Wise uses the live rate at receipt once the guarantee has expired, subject to its protective rate limits.
    - **basis** documented

#### Handle an underfunded scheduled transfer. `fund-scheduled-transfer`

- **actor** sender
- **when** A scheduled transfer draws from a Wise currency balance with insufficient funds.
- **steps**
  1. **balance** Leave the funding balance short on the scheduled date.
  2. **check**
       - **intent** Check the transfer.
       - **perform** dispatchScheduled
- **checks**
  - **funding**
    - **expect** The scheduled payment fails when its funding balance cannot cover the transfer.
    - **basis** documented

#### Choose an amount to add to a currency balance and see whether it was credited. `add-money`

- **actor** sender
- **steps**
  1. **start** Open the balance and choose to add money.
  2. **finish** Read the money-added confirmation.

### Handle changes at the appropriate transfer stage. `manage-transfers`

#### Use the transfer's current status to decide whether I can cancel it or need the recipient's help. `stop-a-transfer`

- **actor** sender
- **steps**
  1. **cancel-scheduled-transfer**
       - **use** cancel-scheduled-transfer
       - **when** For a future schedule.
  2. **cancel-unpaid-transfer**
       - **use** cancel-unpaid-transfer
       - **when** For an unpaid transfer.
  3. **request-return**
       - **use** request-return
       - **when** After completion.

#### Cancel a future transfer in time. `cancel-scheduled-transfer`

- **actor** sender
- **when** A scheduled transfer is still cancelable by 23:59 on the day before sending.
- **steps**
  1. **schedule** Open Scheduled transfers.
  2. **cancel**
       - **intent** Select the transfer and cancel it before the cutoff.
       - **perform** cancelSchedule
  3. **read**
       - **perform** readTransfer
       - **intent** Reopen the canceled schedule and check its status.
- **checks**
  - **schedule**
    - **expect** The scheduled payment can be canceled before dispatch. Changing its amount, date or recipient requires canceling and setting up a new one.
    - **basis** documented
  - **cancelSchedule-cutoff-passed**
    - **expect** After the cancellation cutoff this scheduled instruction cannot be canceled through the example action.
    - **basis** proposed

#### Handle a completed payment sent in error. `request-return`

- **actor** sender
- **when** A completed transfer was delivered to the intended bank account but for the wrong amount.
- **steps**
  1. **status** Try to reverse the completed transfer.
  2. **notify** Contact the recipient about returning the completed payment.
  3. **contact**
       - **intent** Ask the receiving bank to reject the transfer for return.
       - **actor** recipient
       - **perform** returnRoute
- **checks**
  - **recall**
    - **expect** The sender cannot cancel it in Wise. The recipient must ask their bank to reject the payment for a return.
    - **basis** documented

#### Act on the current transfer status. `cancel-unpaid-transfer`

- **actor** sender
- **when** A sender has created a transfer and has not paid for it yet.
- **steps**
  1. **activity**
       - **intent** Open the transfer in Activity.
       - **perform** readTransfer
  2. **cancel**
       - **intent** Choose cancellation and confirm.
       - **perform** cancelUnpaid
- **checks**
  - **inflight**
    - **expect** The unpaid transfer can be canceled from its details. Once a transfer has completed that option is unavailable.
    - **basis** documented
  - **cancelUnpaid-already-completed**
    - **expect** A completed transfer cannot be canceled through its unpaid-transfer action.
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
