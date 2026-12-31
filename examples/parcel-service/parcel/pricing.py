from .weights import billable_weight


def quote(weight, length, width, height, remote, express, insured):
    grams = billable_weight(weight, length, width, height)
    cents = 350
    if grams > 500:
        if grams > 2000:
            if grams > 5000:
                if grams > 20000:
                    raise ValueError("oversized")
                cents += 1200
            cents += 600
        cents += 200
    if remote:
        if express:
            cents += 800
        else:
            cents += 350
    if express:
        cents += 450
    if insured and grams > 1000:
        cents += 100
    return cents
