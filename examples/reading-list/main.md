# Later

- **Format** spec/product

## Product `product`

- **name** Later
- **purpose** Help readers put an article aside and find it again on another device.
- **people**
  - **reader** A person signed in to the same account on both devices.

## Features `features`

### Keep one copy of each article I want to read. `reading-list`

#### Save an article and return to it later. `save-article`

- **actor** reader
- **steps**
  1. **save** Choose Save on the article.
  2. **reopen** Open the reading list on another device.
- **checks**
  - **saved-once** Saving the same article twice leaves one entry that opens the original article.
