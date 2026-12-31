package orders

type Order struct {
	ID     string
	Status string
}

func (o Order) Delivered() bool {
	return o.Status == "delivered"
}
