# Duolingo

- **Format** spec/product

## Product `product`

- **name** Duolingo
- **purpose** Help learners choose a course, complete meaningful practice and sustain a learning routine.
- **scope** Follow one learner across course setup, placement, lessons and practice. Streaks, finite Energy and family access each have their own conditions.
- **people**
  - **learner** The person choosing a language, completing lessons and maintaining a practice routine.
  - **manager** The subscriber who can invite separate accounts to a family plan.

## Features `features`

### Start at a suitable level. `choose-a-course`

- **uses** `["finish-lesson"]`

#### Add a language to my account, find a suitable starting level and finish a lesson on its path. `begin-a-new-language`

- **actor** learner
- **steps**
  1. **add-course**
       - **use** add-course
  2. **find-starting-level**
       - **use** find-starting-level
  3. **finish-lesson**
       - **use** finish-lesson

#### Add a course from the course picker. `add-course`

- **actor** learner
- **steps**
  1. **picker** Open the course picker.
  2. **choose**
       - **intent** Select the add-course tile and choose a new language.
       - **perform** addCourse
- **checks**
  - **course**
    - **expect** The learner can begin setup for the chosen language from the existing account.
    - **basis** documented
    - **when** A learner already has a course in the mobile app.
- **when** An existing learner opens the course picker.

#### Place an experienced learner ahead. `find-starting-level`

- **actor** learner
- **when** An experienced learner is starting a new language that offers a placement test.
- **steps**
  1. **assess** Take the placement test.
  2. **path**
       - **intent** Inspect the resulting path.
       - **perform** placeLearner
- **checks**
  - **placement**
    - **expect** The learner can skip units based on their result and revisit content marked complete by placement.
    - **basis** documented

#### Choose a language, daily goal and starting point for a new learning path. `start-learning`

- **actor** learner
- **steps**
  1. **start** Choose a language during onboarding.
  2. **finish** Review the course starting point.

### Complete practice and revisit skills. `build-a-skill`

#### Award XP for a completed lesson. `finish-lesson`

- **actor** learner
- **when** A learner starts a lesson on their course path.
- **steps**
  1. **practice** Work through the lesson exercises.
  2. **finish**
       - **intent** Finish the lesson and see the XP earned for this attempt.
       - **perform** finishLesson
- **checks**
  - **earn**
    - **expect** The learner earns XP for completion.
    - **basis** documented

#### Revisit a previous course section. `revisit-section`

- **actor** learner
- **when** The learner has completed an earlier section and progressed to another.
- **steps**
  1. **sections** Open the section list.
  2. **return**
       - **intent** Select the earlier section, then close the list to return.
       - **perform** openSection
- **checks**
  - **review**
    - **expect** Earlier units are accessible for review and the learner can return to their current position.
    - **basis** documented
  - **openSection-locked**
    - **expect** An unearned future unit cannot be opened by the review flow in this example.
    - **basis** proposed

#### Find targeted skill practice on mobile. `practice-a-skill`

- **actor** learner
- **when** The current iOS language course has targeted skill practice available.
- **steps**
  1. **hub** Open Practice from the barbell or expanded menu.
  2. **session**
       - **intent** Select a listening or speaking practice session.
       - **perform** startPractice
- **checks**
  - **practice**
    - **expect** The learner can start that targeted skill independently of the next lesson in the path.
    - **basis** documented

#### Treat end-of-lesson mistake review differently. `account-for-energy`

- **actor** learner
- **when** The learner is on a release using Energy and has made an error in a lesson.
- **steps**
  1. **exercises** Observe Energy during regular exercises.
  2. **correction**
       - **intent** Review the mistakes at the end.
       - **perform** exerciseCost
- **checks**
  - **energy**
    - **expect** Regular lesson activity uses Energy and the end-of-lesson mistake review costs none.
    - **basis** documented

#### Return to mistakes from earlier exercises for another attempt. `review-mistakes`

- **actor** learner
- **steps**
  1. **start** Find the Mistakes collection in Practice.
  2. **finish** Inspect the mistakes that are available or remain after practice.

### Sustain practice and access over time. `keep-practicing`

#### Protect one missed practice day. `protect-streak`

- **actor** learner
- **when** The learner equips a streak freeze before a day without a lesson.
- **steps**
  1. **miss** Miss that practice day.
  2. **resume**
       - **intent** Complete the next day's lesson.
       - **perform** advancePracticeDay
- **checks**
  - **streak**
    - **expect** The freeze covers the gap so the existing streak continues.
    - **basis** documented

#### Share a subscription using separate accounts. `share-family-plan`

- **actor** manager
- **when** A manager has a family plan with an available place and a second learner has an individual account.
- **steps**
  1. **invite** Invite the learner.
  2. **accept**
       - **intent** Accept the invitation using the separate learner account.
       - **actor** learner
       - **perform** acceptFamilyInvite
- **checks**
  - **family**
    - **expect** The invited learner gets Super benefits on their own account under the manager's subscription.
    - **basis** documented
  - **acceptFamilyInvite-plan-full**
    - **expect** A full plan cannot admit another separate learner.
    - **basis** proposed

#### Check freeze coverage and the options for refilling it. `manage-freezes`

- **actor** learner
- **steps**
  1. **start** Open the learning path and its streak information.
  2. **finish** Inspect the freeze or streak calendar.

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
