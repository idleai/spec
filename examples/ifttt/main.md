# IFTTT automation workspace

- **Format** spec/product

## Product `product`

- **id** ifttt-workspace
- **name** IFTTT automation workspace
- **revision** `4`
- **purpose** Let an account owner connect services, turn a trigger and action into an Applet, and find out what ran.
- **scope** Product behavior and captured web and iOS experiences for the automation workspace starter.
- **people**
  - **visitor** A person starting or resuming account access.
  - **member** The signed-in person who owns the Applets and service connections.
- **checks**
  - **authenticated**
    - **expect** Workspace actions require a session. Account-level lists contain only the member's own records.
    - **basis** proposed

## Features `features`

### Find useful automations and the services available to this account. `discover`

#### When starting on a new device, obtain an account session to reach the workspace. `start-session`

- **actor** visitor
- **steps**
  1. **start** Enter the sign-in experience.
  2. **method** Choose an authentication method.
  3. **details** Supply the requested account information.
- **service** identity

#### When looking for something to automate, inspect suggestions to find a useful starting point. `discover-applets`

- **actor** member
- **steps**
  1. **interests** Select services of interest.
  2. **suggestions**
       - **intent** Inspect suggested automations.
       - **perform** getRecommendations
  3. **explore** Continue exploring the catalog.

#### Before configuring an automation, see which service accounts are available. `browse-services`

- **actor** member
- **steps**
  1. **open** Open the account's service list.
  2. **browse**
       - **intent** Inspect the service entries.
       - **perform** listConnections

### Choose a trigger and an action, save the Applet, and manage it later. `applets`

- **uses** `["browse-services"]`

#### Set up an automation and see whether it has run. `create-and-check`

- **actor** member
- **steps**
  1. **services**
       - **use** browse-services
  2. **create**
       - **use** create-applet
  3. **inspect**
       - **use** inspect-applet
  4. **runs**
       - **use** inspect-activity

#### Choose a trigger and an action so the automation can be saved and revisited. `create-applet`

- **actor** member
- **steps**
  1. **trigger** Choose the event that starts the automation.
  2. **action** Configure what should happen when the event occurs.
  3. **review**
       - **intent** Review the complete Applet and finish it.
       - **perform** createApplet
  4. **saved** Inspect the saved Applet.
- **checks**
  - **valid-applet**
    - **expect** Saving requires a title, a trigger and an action. Success gives the active Applet an identity.
    - **basis** proposed
  - **documented-create**
    - **when** The author wants a benign automation with one trigger and one action, such as adding a song to a playlist.
    - **expect** The completed Applet becomes available in My Applets.
    - **basis** documented

#### Find a saved Applet and inspect its current configuration. `inspect-applet`

- **actor** member
- **steps**
  1. **select**
       - **intent** Find the Applet in the workspace.
       - **perform** listApplets
  2. **detail**
       - **intent** Read its connection and run state.
       - **perform** getApplet
- **checks**
  - **private-applet**
    - **expect** An Applet owned by another account appears unavailable in the same way as an unknown Applet.
    - **basis** proposed
  - **saved-readable**
    - **expect** The owner can read back the saved Applet and its current state.
    - **basis** proposed

#### Retire an automation and see its archived state when reading it again. `archive-applet`

- **actor** member
- **steps**
  1. **choose**
       - **intent** Choose the archive action on an Applet.
       - **perform** archiveApplet
  2. **archive** Inspect the archive view.
  3. **active-list**
       - **intent** Check which Applets can still run.
       - **perform** listActiveApplets
  4. **restore**
       - **perform** restoreApplet
       - **intent** Restore the archived Applet after its required services are connected.
       - **when** The owner explicitly asks to recover this Applet.
- **checks**
  - **archive-state**
    - **expect** Archiving preserves the existing Applet. Repeating the action leaves it archived.
    - **basis** proposed
  - **documented-archive**
    - **when** The author has a custom Applet they want to take out of the active list.
    - **expect** The Applet leaves the active list and can be recovered without rebuilding its configuration.
    - **basis** documented
  - **service-required**
    - **expect** Restoring the example Applet requires both of its service connections.
    - **basis** proposed

#### Grant an Applet access to my service account. `authorize-service`

- **actor** member
- **when** An Applet requires an external service that the user has not connected.
- **steps**
  1. **choose** Choose the service.
  2. **authorize**
       - **intent** Review the requested access and agree.
       - **perform** authorizeService
- **checks**
  - **documented-connect**
    - **when** An Applet requires an external service that the user has not connected.
    - **expect** The service connection is available for the Applet after the user grants access.
    - **basis** documented

#### Pause an Applet and resume it with the same configuration. `suspend-applet`

- **actor** member
- **when** An enabled Applet appears in My Applets.
- **steps**
  1. **pause**
       - **intent** Switch the connected control off.
       - **perform** setAppletEnabled
  2. **resume**
       - **intent** Switch it on again.
       - **perform** setAppletEnabled
- **checks**
  - **documented-off**
    - **when** An enabled Applet appears in My Applets.
    - **expect** The owner can temporarily disable and later re-enable the same Applet.
    - **basis** documented

#### Remove a service and recover affected Applets after reconnecting. `remove-service`

- **actor** member
- **when** The user has a service connection used by existing Applets.
- **steps**
  1. **remove**
       - **intent** Remove that connection.
       - **perform** removeConnection
  2. **reconnect** Inspect the affected Applets and the archive.
  3. **reauthorize**
       - **use** authorize-service
       - **when** The owner wants to reconnect this service.
  4. **restore**
       - **perform** restoreApplet
       - **when** All required services are connected and the owner requests restoration.
- **checks**
  - **documented-disconnect**
    - **when** The user has a service connection used by existing Applets.
    - **expect** The affected Applets are archived. Reconnecting the service makes it possible to restore them from the archive.
    - **basis** documented

### See which Applets actually ran and what each run recorded. `activity`

#### When checking an automation, distinguish recorded runs from changes to its configuration. `inspect-activity`

- **actor** member
- **steps**
  1. **feed**
       - **intent** Look over the account activity feed.
       - **perform** listActivity
  2. **history**
       - **intent** Inspect recorded Applet runs.
       - **perform** listRuns
- **checks**
  - **recorded-runs**
    - **expect** Saving or changing an Applet does not count as an execution. Its run history can be empty.
    - **basis** proposed
  - **documented-history**
    - **when** An Applet has run, failed or skipped an action.
    - **expect** The activity feed distinguishes the run's status and lets the owner investigate the affected Applet.
    - **basis** documented

#### Estimate when a polling trigger can pick up a new event on my plan. `check-polling-interval`

- **actor** member
- **when** The user is choosing between a polling trigger on Free and one on Pro.
- **steps**
  1. **compare**
       - **intent** Compare the documented trigger-check interval for those plans.
       - **perform** pollingInterval
- **checks**
  - **documented-poll**
    - **when** The user is choosing between a polling trigger on Free and one on Pro.
    - **expect** Free polling checks about hourly and Pro polling checks about every five minutes.
    - **basis** documented

#### Skip an action when the trigger data and query results meet my filter condition. `filter-action`

- **actor** member
- **when** A configured filter is intended to suppress an ordinary notification for a specified event.
- **steps**
  1. **trigger** Fire the trigger with that event.
  2. **evaluate**
       - **intent** Evaluate the filter before the action.
       - **perform** evaluateFilter
- **checks**
  - **documented-filter**
    - **when** A configured filter is intended to suppress an ordinary notification for a specified event.
    - **expect** The filter can skip the action after the trigger and any queries have run.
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
