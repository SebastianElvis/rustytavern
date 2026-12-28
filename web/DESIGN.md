---
name: RustyTavern
description: One local user chats with a character on a warm ivory page.
colors:
  clay: "#844936"
  page-title: "#503729"
  active-page: "#763e2d"
  row-hover: "#f4eade"
  send: "#985d47"
  send-hover: "#7e4735"
  sage: "#55674d"
  warning: "#8a392b"
  ivory: "#fcf7ef"
  paper: "#fffaf4"
  oatmeal: "#f3e9dd"
  panel: "#f7eee4"
  selection: "#e9d6c7"
  hover: "#eedfd1"
  line: "#e4d6c7"
  ink: "#443831"
  prose: "#42372f"
  muted: "#746459"
typography:
  mobile-page-title:
    fontFamily: "Georgia, serif"
    fontSize: "25px"
    fontWeight: 400
  welcome:
    fontFamily: "Georgia, serif"
    fontSize: "32px"
    fontWeight: 400
  title:
    fontFamily: "-apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif"
    fontSize: "21px"
    fontWeight: 600
    lineHeight: 1.25
  message:
    fontFamily: "Georgia, serif"
    fontSize: "19px"
    lineHeight: 1.56
  body:
    fontFamily: "-apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif"
    fontSize: "16px"
    lineHeight: 1.45
  action:
    fontFamily: "-apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif"
    fontSize: "15px"
    fontWeight: 500
    lineHeight: 1.45
  detail:
    fontSize: "14px"
    fontWeight: 400
    lineHeight: 1.45
  code:
    fontFamily: "ui-monospace, monospace"
    fontSize: "14px"
    lineHeight: 1.55
rounded:
  field: "9px"
  button: "10px"
  portrait: "13px"
  composer: "17px"
spacing:
  row: "8px"
  composer: "10px"
  approval: "16px"
  space: "36px"
components:
  button-primary:
    backgroundColor: "{colors.send}"
    textColor: "{colors.paper}"
    typography: "{typography.action}"
    rounded: "{rounded.button}"
    padding: "8px 19px"
  button-primary-hover:
    backgroundColor: "{colors.send-hover}"
  button-outline:
    textColor: "{colors.ink}"
    typography: "{typography.action}"
    rounded: "{rounded.button}"
    padding: "8px 12px"
  button-stop:
    textColor: "{colors.warning}"
    typography: "{typography.action}"
    rounded: "{rounded.button}"
    padding: "8px 12px"
  button-tools:
    textColor: "{colors.muted}"
    typography: "{typography.action}"
    rounded: "{rounded.button}"
    padding: "8px 12px"
  button-tools-pressed:
    backgroundColor: "{colors.hover}"
  field:
    backgroundColor: "{colors.paper}"
    typography: "{typography.body}"
    rounded: "{rounded.field}"
    padding: "10px 12px"
  navigation:
    width: "100%"
    textColor: "{colors.ink}"
    padding: "13px 3px"
  message:
    typography: "{typography.message}"
    textColor: "{colors.prose}"
  composer:
    backgroundColor: "{colors.paper}"
    rounded: "{rounded.composer}"
    padding: "{spacing.composer}"
  approval:
    backgroundColor: "{colors.paper}"
    rounded: "{rounded.composer}"
    padding: "{spacing.approval}"
---

# Design System: RustyTavern

## Overview

**Creative North Star: "The open page"**

The transcript shows user messages on the right and character messages on the left. Each chat bubble has a speaker name and a portrait.

The composer stays below the transcript. The wrench opens Tools. The paperclip attaches an image.
Image and Video open separate forms in the composer. The app keeps the chat draft.
Generate prompt fills the scene or motion field. Upload shows a thumbnail beside the reference selector.

**Key Characteristics:**

- Warm ivory background
- Serif messages and sans serif controls
- One composer with attachment, Tools, Image, Video and Send controls

## Colors

Brown text and warm backgrounds keep the transcript easy to scan.

### Primary

- **Clay** marks the character name, links and disclosure controls.
- **Send** fills the primary button. **Send Hover** darkens the button.

### Secondary

- **Sage** marks the user's name.
- **Warning** marks Stop, destructive actions and error text.

### Neutral

- **Ivory** fills the page. **Paper** fills fields and the composer.
- **Oatmeal** fills the navigation column. **Panel** fills the right panel.
- **Selection** marks the current chat. **Hover** marks a button under the pointer.
- **Line** separates rows and columns.
- **Ink** marks controls. **Prose** marks messages. **Muted** marks details.

**The Speaker Rule.** Each message names its speaker. Color reinforces the name.

## Typography

Georgia gives dialogue and the welcome title a common shape. Controls use the system sans serif font. Tool arguments use a monospace font.

### Hierarchy

- The welcome title uses 32px. The brand uses 24px.
- Chat and panel titles use 21px. Section headings use 17px.
- Messages start at 19px. The user can adjust the size from 16px to 32px.
- Fields use 16px. The composer uses 17px. Standard buttons use 15px.
- Details and code use 14px. Recent chat details use 13px.

## Layout

The transcript and composer share a center line and a maximum width of 780px.

The navigation column uses 20vw within a range of 260px to 304px.
Sidebar pages and chat settings use a 720px content column.
The navigation highlights the current page. Each settings row pairs an icon and a label with a summary.
The summary moves below the label at 620px. The page title uses Georgia at 32px on desktop and 25px on small screens.
The chat menu opens beside the ellipsis button. The right panel uses 405px for forms and tools. Each column scrolls independently.
Messages use a 14px gap beside the portrait. At transcript widths of 600px or less, each portrait sits beside the name. The default gap between messages is 36px.

| Maximum width | Change |
| --- | --- |
| 1399px | The open panel hides the navigation column. |
| 1120px | The header hides the text on the chat settings button. |
| 960px | Navigation opens over the chat. |
| 800px | The panel fills the window. The chat uses 16px side margins and 18px titles. |
| 520px | The line height falls to 1.47. |

## Elevation & Depth

Thin borders separate the navigation column, header and panel.
The composer, approval request and slash menu use the same shadow (`0 3px 10px #69452e08`).
A press moves an enabled button down 1px.

## Shapes

Portraits use a 50px by 59px crop with 13px corners.
List portraits use a 37px by 45px crop with 9px corners.
Buttons use 10px corners. The composer and approval request use 17px corners.

## Components

- **Buttons.** Send and Allow once use a solid fill. Deny and Stop use an outline. Tools keeps its hover fill while the panel stays open. Disabled buttons use 48% opacity.
- **Fields.** A label sits above each panel field. Keyboard focus adds a 2px outline with a 2px gap. The composer changes its border color on focus.
- **Navigation.** Panel rows use a thin bottom border. A second line shows a description or status. A chevron points to the next view.
- **Messages.** Each name sits above the text. Hover or keyboard focus reveals the message menu. At 800px or less, the menu stays visible.
- **Composer.** Tools sits on the left. Stop replaces Send on the right during a reply. A blank draft disables Send.
- **Approval.** The request shows the tool arguments above Deny and Allow once. Each decision applies to one call.
- **Errors.** An alert uses dark red text on a pale peach background. A dismiss button closes the alert.

## Do's and Don'ts

### Do:

- **Do** keep the transcript and composer on the same center line.
- **Do** show MCP server status in text.

### Don't:

- **Don't** use color alone to identify a speaker.
- **Don't** align the text inside character messages to the right.
