-- Test reference foods (made-up values) for the browser tests: the embedded Ciqual file may be empty.
INSERT INTO foods (id, name, name_key, food_group, kcal, protein, carbs, fat, incomplete) VALUES
  (900001, 'Riz basmati, cuit', 'riz basmati, cuit', 'pâtes, riz et céréales', 130, 3, 28, 0.3, false),
  (900002, 'Œuf, cru', 'oeuf, cru', 'œufs', 140, 12.5, 0.5, 10, false),
  (900003, 'Carotte, crue', 'carotte, crue', 'légumes', 36, 0.8, 7, 0.3, false)
ON CONFLICT (id) DO NOTHING;
