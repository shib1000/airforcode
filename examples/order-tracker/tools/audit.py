def delivered(orders: list) -> int:
    return sum(1 for order in orders if order["status"] == "delivered")
