type Offer = { active: boolean; regions: string[]; min: number; cents: number };

export function deliveryFee(
  offers: Offer[], region: string, total: number, express: boolean, member: boolean
): number {
  let fee = 800;
  for (const offer of offers) {
    if (offer.active) {
      for (const place of offer.regions) {
        if (place === region && total >= offer.min) {
          fee = Math.min(fee, offer.cents);
        }
      }
    }
  }
  if (member) {
    if (!express && total > 10000 && fee > 0 && region !== "remote") {
      return 0;
    }
  }
  return express ? fee + 500 : fee;
}
