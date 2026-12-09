-- Test reference foods (made-up values, names marked "test" so they never clash with the real Ciqual foods) for the browser tests.
INSERT INTO foods (id, name, name_key, food_group, kcal, protein, carbs, fat, incomplete) VALUES
  (900001, 'Riz basmati test, cuit', 'riz basmati test, cuit', 'pâtes, riz et céréales', 130, 3, 28, 0.3, false),
  (900002, 'Œuf test, cru', 'oeuf test, cru', 'œufs', 140, 12.5, 0.5, 10, false),
  (900003, 'Carotte test, crue', 'carotte test, crue', 'légumes', 36, 0.8, 7, 0.3, false)
ON CONFLICT (id) DO NOTHING;
