| caso | variante | reparto por reglas | medido | coincide | nulo (iguales) | nulo coincide |
|---|---|---|---|---|---|---|
| Q6 PC+MELINA | literal | [(0, 23), (24, 47)] | [(0, 17), (18, 47)] | false | [(0, 23), (24, 47)] | false |
| Q6 PC+MELINA | con nucleos | [(0, 18), (19, 47)] | [(0, 17), (18, 47)] | true | [(0, 23), (24, 47)] | false |
| gpt-oss PC+MELINA | literal | [(0, 7), (8, 35)] | [(0, 6), (7, 35)] | true | [(0, 17), (18, 35)] | false |
| gpt-oss PC+MELINA | con nucleos | [(0, 7), (8, 35)] | [(0, 6), (7, 35)] | true | [(0, 17), (18, 35)] | false |
| Q6 PC+srv+MELINA | literal | [(0, 23), (24, 47)] | [(0, 17), (18, 47)] | true | [(0, 15), (16, 31), (32, 47)] | false |
| Q6 PC+srv+MELINA | con nucleos | [(0, 18), (19, 47)] | [(0, 17), (18, 47)] | true | [(0, 15), (16, 31), (32, 47)] | false |
| gpt-oss 3 nodos | literal | [(0, 7), (8, 21), (22, 35)] | [(0, 6), (7, 20), (21, 35)] | true | [(0, 11), (12, 23), (24, 35)] | false |
| gpt-oss 3 nodos | con nucleos | [(0, 7), (8, 23), (24, 35)] | [(0, 6), (7, 20), (21, 35)] | false | [(0, 11), (12, 23), (24, 35)] | false |
