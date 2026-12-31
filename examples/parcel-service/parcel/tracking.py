def latest_status(events: list) -> str:
    if not events:
        return "pending"
    return max(events, key=lambda event: event["time"])["status"]
