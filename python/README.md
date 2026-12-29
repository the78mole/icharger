# icharger

Driver for Junsi iCharger X6 and X12 battery chargers over USB, written in
Rust.

```python
import icharger

with icharger.Charger.open("control") as charger:
    print(charger.info.model, charger.measure().input_voltage)
    charger.start("charge", slot=0, chemistry="LiPo", cells=6)
```

Closing the connection does **not** stop the charger. More in the
[README of the project](https://github.com/the78mole/icharger#readme).
