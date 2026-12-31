import { pending } from "./events.js";

export function notify(events, send) {
  pending(events).forEach(async event => {
    await send(event.id);
  });
}
