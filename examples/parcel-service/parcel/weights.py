from math import ceil


def billable_weight(grams: int, length: int, width: int, height: int) -> int:
    """Use centimeters for dimensions and charge the greater of actual and volume weight."""
    volume_weight = ceil(length * width * height / 5)
    return max(grams, volume_weight)
