"""Carrier selection. Order matters when multiple carriers qualify."""


def choose_carrier(carriers, zone, weight, fragile, priority, fallback):
    candidates = []
    for carrier in carriers:
        if carrier["active"]:
            for region in carrier["zones"]:
                if zone == region:
                    if weight <= carrier["limit"]:
                        candidates.append(carrier)
                        break

    for carrier in candidates:
        if fragile and not carrier["fragile"]:
            continue
        if priority and carrier["express"] and carrier["insured"] and carrier["tracked"]:
            return carrier["name"]
        if not priority:
            return carrier["name"]
    return fallback
