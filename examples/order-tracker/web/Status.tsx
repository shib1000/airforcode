type State = "pending" | "shipped" | "delivered";

export function Status({ state }: { state: State }) {
  return <span role="status">{state}</span>;
}
