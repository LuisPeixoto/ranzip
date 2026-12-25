# Building Oficina with Ranzip

Oficina is a work order system for a repair shop: the attendant registers the customer and the equipment, the technician writes the quote, the
customer approves it from a link, and the manager keeps stock, users and figures. This page follows it from the first request to the system in
use. Every step is told in the [journal](journal.md), and what went wrong is judged in the
[audit](../../audits/phase-28-building-oficina.md).

Under each pair, the first picture is Ranzip and the second is Oficina, or what was generated of it.

## The request

The shop was described in a file and attached to the assistant, which proposed a plan: design first, then the build, each with its envelope.

![The plan in the assistant](ranzip/03-plan.png)

![What the plan has to cover](oficina/03-plan.png)

## Requirements and screens, before any code

![The requirements to review](ranzip/04-requirements.png)

![The drawing of the order screen](oficina/04b-screens.png)

A change was asked before **Start**, then the build began.

![Start](ranzip/07-start.png)

![The tasks](oficina/07-start.png)

## The build

The application was quit in the middle of a round and opened again; the round went on. A change was asked while the team worked, planned by
the architects and approved by a person.

![The change that was planned](ranzip/10c-change-planned.png)

![The quote page it changes](oficina/10c-change-planned.png)

## Green, and broken

The team handed over with 245 tests passing and an approving review. Using the system showed that an order could not be opened without a
photo, quote lines could not be created and the attendant could not deliver.

![The question of the team](ranzip/13-question-screen-proofs.png)

![An order without a photo refused](oficina/13b-order-without-photo-refused.png)

The defects went back to the team through the application. The first fix broke the buttons that add quote lines; the second repaired them.

![The second fix](ranzip/13i-second-change.png)

![A line refused](oficina/13h-add-line-refused.png)

## Accepted and delivered

![Accepting a screen by name](ranzip/13p-accept-by-name.png)

![The screen accepted](oficina/13p-accept-by-name.png)

![The confirmation of the delivery](ranzip/14c-deliver-confirm.png)

The delivery was undone, the branch was gone, and it was delivered again.

## In use, from a clean clone

252 of 252 tests passed. Every screen was used in every role.

![Every screen on a phone](oficina/16-real-use-phone.png)

![Every screen on a computer](oficina/16-real-use-desktop.png)

## Maintenance

One small change was asked: an order whose customer link expired must say so.

![The request](ranzip/17a-maintenance-request.png)

![The new message](oficina/17f-maintenance-delivered.png)

This is the attendant's view; the technician also has the button that sends the quote again. It took one round, and the 253 tests passed.
