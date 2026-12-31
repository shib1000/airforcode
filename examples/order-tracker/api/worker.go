package orders

import "encoding/json"

func Notify(order Order, send func([]byte)) {
	payload, _ := json.Marshal(order)
	go send(payload)
}
