export function pending(events) {
  return events.filter(event => event.status === "pending");
}
