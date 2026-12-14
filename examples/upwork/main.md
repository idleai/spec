# Upwork

- **Format** spec/product

## Product `product`

- **name** Upwork
- **purpose** Help clients and freelancers turn a job into agreed work and payment under the contract terms.
- **scope** Follow a job from publication through proposals and accepted terms, then distinguish funded milestones from protected hourly work.
- **people**
  - **client** A hiring business that publishes work, compares applicants and agrees to contract terms.
  - **freelancer** The professional who applies for work, accepts an offer and submits work or time for payment.
  - **system** Upwork releasing eligible funds when the review period ends.

## Features `features`

### Match a client need with suitable proposals. `find-work`

#### Publish a freelance job. `publish-job`

- **actor** client
- **when** A client has a project to recruit for and has entered a job title and description.
- **steps**
  1. **open** Open the job-posting workflow.
  2. **publish**
       - **intent** Review and post the job.
       - **perform** publishJob
- **checks**
  - **post**
    - **expect** The job becomes a posted opportunity for freelancers to submit proposals.
    - **basis** documented

#### Apply with price and cover letter. `submit-proposal`

- **actor** freelancer
- **when** An open job uses a written proposal and the freelancer has the required Connects.
- **steps**
  1. **terms** Set the rate or bid.
  2. **apply**
       - **intent** Write a cover letter and send the proposal.
       - **perform** submitProposal
- **checks**
  - **submit**
    - **expect** The proposal with its bid and letter is submitted for client review.
    - **basis** documented
  - **submitProposal-job-closed**
    - **expect** A proposal can be submitted only to a published opening.
    - **basis** proposed

#### Choose whether to boost a proposal. `choose-boost`

- **actor** freelancer
- **when** A freelancer is eligible to boost an application on an open job.
- **steps**
  1. **cost**
       - **intent** Inspect the boost bid and total.
       - **perform** priceBoost
  2. **send**
       - **intent** Submit with the boost amount set to zero.
       - **perform** submitProposal
- **checks**
  - **boost**
    - **expect** The regular proposal reaches the client without an optional boost charge. A positive bid would add to the required Connects.
    - **basis** documented

#### Withdraw and reapply to an eligible job. `withdraw-and-reapply`

- **actor** freelancer
- **when** The job remains open and the original proposal was unboosted and had no Uma video interview.
- **steps**
  1. **withdraw**
       - **intent** Withdraw the proposal.
       - **perform** withdrawProposal
  2. **replace**
       - **intent** Submit a replacement on the same job.
       - **perform** reapply
- **checks**
  - **withdraw**
    - **expect** The old Connects stay spent and a replacement application requires new Connects.
    - **basis** documented
  - **reapply-ineligible**
    - **expect** The replacement example requires a withdrawn, unboosted proposal on the still-open job.
    - **basis** proposed

#### Shortlist a submitted applicant. `shortlist-applicant`

- **actor** client
- **when** A client has a live job with a freelancer's bid and cover letter.
- **steps**
  1. **inbox** Open the job's proposals.
  2. **shortlist**
       - **intent** Shortlist the applicant and open the Shortlisted tab.
       - **perform** shortlistProposal
- **checks**
  - **review**
    - **expect** The client can find that proposal in the shortlisted group.
    - **basis** documented

#### Create an account and reach the profile builder. `set-up-account`

- **actor** freelancer
- **steps**
  1. **start** Open sign-up.
  2. **finish** Reach the invitation to create a freelancer profile.

#### Describe my skills and experience so clients can assess my work. `build-profile`

- **actor** freelancer
- **steps**
  1. **start** Start my profile.
  2. **finish** Open the jobs feed and see outstanding verification requirements.

#### Find openings relevant to my skills before spending Connects on an application. `search-jobs`

- **actor** freelancer
- **steps**
  1. **start** Open the job feed.
  2. **finish** Inspect results for my search.

#### Find a draft or open hiring project from the client dashboard. `manage-job-posts`

- **actor** client
- **steps**
  1. **start** Open the hiring dashboard.
  2. **finish** Filter the job-post list by status.

#### Find my submitted proposal and the actions available for it. `inspect-submission`

- **actor** freelancer
- **steps**
  1. **start** Open the submitted proposal.
  2. **finish** Inspect the submitted proposals list.

### Commit both parties to terms. `agree-terms`

- **uses** `["publish-job", "submit-proposal", "shortlist-applicant"]`

#### Publish an opening, compare applicants and agree to terms with the selected freelancer. `fill-an-opening`

- **actor** client
- **steps**
  1. **publish-job**
       - **use** publish-job
  2. **submit-proposal**
       - **use** submit-proposal
       - **actor** freelancer
  3. **shortlist-applicant**
       - **use** shortlist-applicant
  4. **hire-freelancer**
       - **use** hire-freelancer

#### Convert an accepted offer to a contract. `hire-freelancer`

- **actor** client
- **when** A client has chosen a candidate and set the terms of a direct offer from the job.
- **steps**
  1. **offer** Send the offer.
  2. **accept**
       - **intent** Accept the offered terms.
       - **actor** freelancer
       - **perform** acceptOffer
  3. **contract**
       - **perform** readContract
       - **intent** Find the contract created from the accepted offer.
- **checks**
  - **hire**
    - **expect** The accepted offer becomes a contract between the parties.
    - **basis** documented
  - **acceptOffer-wrong-freelancer**
    - **expect** Only the freelancer addressed by the example offer can accept its terms.
    - **basis** proposed

### Pay for eligible work. `get-paid`

#### Release an unreviewed fixed-price milestone. `settle-milestone`

- **actor** freelancer
- **when** A freelancer submits the work for a funded fixed-price milestone through the workroom.
- **steps**
  1. **submit** Submit the funded milestone in the workroom to start the review period.
  2. **release**
       - **intent** Release the submitted milestone to the freelancer.
       - **actor** system
       - **perform** settleMilestone
       - **when** The client has taken no action for 14 days.
- **checks**
  - **milestone**
    - **expect** The funds release automatically to the freelancer after the review period.
    - **basis** documented

#### Distinguish manual time from tracked time. `record-work-time`

- **actor** freelancer
- **when** An hourly contract allows manual time and a freelancer has worked offline.
- **steps**
  1. **manual**
       - **intent** Enter manual hours in the work diary.
       - **perform** recordTime
  2. **compare** Compare them with eligible tracked hours.
- **checks**
  - **hourly**
    - **expect** Manual hours appear in the work diary and lack Upwork Hourly Protection.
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
