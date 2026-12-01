// Choices of the onboarding questionnaire (#119), as shown on each step.

export const sexItems = [
  { value: 'male', label: 'Homme' },
  { value: 'female', label: 'Femme' },
  { value: 'unspecified', label: 'Je préfère ne pas dire', description: 'Moyenne des deux formules' },
]

export const bodyItems = [
  { value: 'very_lean', label: 'Très sec', description: 'Muscles bien visibles' },
  { value: 'lean', label: 'Sec', description: 'Plutôt athlétique' },
  { value: 'average', label: 'Moyen' },
  { value: 'overweight', label: 'Un peu enveloppé' },
  { value: 'obese', label: 'Nettement enveloppé' },
  { value: 'unknown', label: 'Je ne sais pas', description: 'Estimé depuis la taille, le poids et l\'âge' },
]

export const workItems = [
  { value: 'seated', label: 'Assis', description: 'Bureau, télétravail, conduite' },
  { value: 'seated_moving', label: 'Assis, avec des déplacements', description: 'Enseignant, trajets à pied ou à vélo' },
  { value: 'standing', label: 'Debout, en marchant', description: 'Vente, soins, service, cuisine' },
  { value: 'manual', label: 'Manuel', description: 'Artisan, magasinier, jardinier' },
  { value: 'heavy_manual', label: 'Manuel lourd', description: 'Bâtiment, agriculture, déménagement' },
]

export const walkingItems = [
  { value: 'low', label: 'Peu' },
  { value: 'medium', label: 'Un peu chaque jour' },
  { value: 'high', label: 'Beaucoup', description: 'Plus d\'une heure par jour' },
]

export const sportItems = [
  { value: true, label: 'Je note mes séances', description: 'Chaque séance notée ajoute la moitié de sa dépense à l\'objectif du jour (recommandé)' },
  { value: false, label: 'Je ne note pas mes séances', description: 'Ton sport habituel est inclus dans l\'objectif de tous les jours' },
]

export const kindItems = [
  { value: 'walking', label: 'Marche rapide' },
  { value: 'cycling', label: 'Vélo' },
  { value: 'running', label: 'Course' },
  { value: 'swimming', label: 'Natation' },
  { value: 'strength', label: 'Musculation' },
  { value: 'team_sport', label: 'Sport collectif' },
  { value: 'other', label: 'Autre' },
]

export const aimItems = [
  { value: 'lose', label: 'Perdre du poids' },
  { value: 'maintain', label: 'Garder mon poids' },
  { value: 'gain', label: 'Prendre du poids', description: 'Prise de muscle' },
]

export const conditionItems = [
  { value: 'pregnant', label: 'Enceinte ou allaitante' },
  { value: 'diabetes', label: 'Diabète traité' },
  { value: 'kidney', label: 'Maladie rénale' },
  { value: 'eating_disorder', label: 'Antécédent de trouble alimentaire' },
]

export const steps = ['Toi', 'Silhouette', 'Activité', 'Sport', 'But', 'Santé', 'Résultat']
