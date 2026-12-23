export const guestPresets = [
  {id: 'garden', name: 'Garden', description: 'Fresh and relaxed', color: '#355e43'},
  {id: 'terracotta', name: 'Terracotta', description: 'Warm and welcoming', color: '#914b35'},
  {id: 'midnight', name: 'Midnight', description: 'Modern and refined', color: '#263c48'},
  {id: 'bistro', name: 'Bistro', description: 'Classic and intimate', color: '#594638'},
  {id: 'citrus', name: 'Citrus', description: 'Bright and lively', color: '#80511e'},
  {id: 'berry', name: 'Berry', description: 'Rich and expressive', color: '#713d51'},
  {id: 'coastal', name: 'Coastal', description: 'Calm and airy', color: '#246076'},
  {id: 'olive', name: 'Olive', description: 'Rustic and natural', color: '#505f32'},
  {id: 'saffron', name: 'Saffron', description: 'Golden and vibrant', color: '#805314'},
  {id: 'plum', name: 'Plum', description: 'Bold and elegant', color: '#563b65'},
  {id: 'slate', name: 'Slate', description: 'Clean and contemporary', color: '#3e4c5a'},
  {id: 'rose', name: 'Rose', description: 'Soft and inviting', color: '#874f50'},
  {id: 'mint', name: 'Mint', description: 'Crisp and fresh, with checks', color: '#2f6f5c'},
  {id: 'sky', name: 'Sky', description: 'Light and open, with waves', color: '#2f6496'},
  {id: 'peach', name: 'Peach', description: 'Sunny and friendly, with scallops', color: '#a65838'},
  {id: 'lavender', name: 'Lavender', description: 'Gentle and calm, with plaid', color: '#5d4f99'},
  {id: 'charcoal', name: 'Charcoal', description: 'Dark, with amber', color: '#2a2e33', dark: true},
  {id: 'espresso', name: 'Espresso', description: 'Dark and cosy', color: '#3a2a22', dark: true},
  {id: 'night', name: 'Night', description: 'Dark blue and starry', color: '#1c2a48', dark: true},
  {id: 'forest', name: 'Forest', description: 'Dark green and lush', color: '#1f3a2c', dark: true},
];

export const presetFor = id => guestPresets.find(preset => preset.id === id) || guestPresets[0];

/** Guest page layouts. Each works with any colour style above: it changes the page's shape, type
 * and how dishes are shown. */
export const guestLayouts = [
  {id: 'classic', name: 'Classic', description: 'Dish cards in two columns. Suits most restaurants.'},
  {id: 'menu', name: 'Menu card', description: 'Like a printed menu: serif type, dotted lines to the prices. Bistros, wine bars, fine dining.'},
  {id: 'gallery', name: 'Photo grid', description: 'Large dish photos in a grid. Cafés, bakeries, brunch, anywhere the food sells itself.'},
  {id: 'bold', name: 'Bold', description: 'Big capitals, thick outlines, price tags. Street food, burgers, takeaway.'},
  {id: 'minimal', name: 'Minimal', description: 'Plain text, thin lines and space. Coffee bars, ramen, modern kitchens.'},
];

/** A few colour style and layout pairs that suit most places, shown before the full choice. They
 * are far apart on purpose, so the four already cover a fresh, a classic, a photo-led and a bold
 * look. Their descriptions must not repeat the full lists' words: the UI test finds those by text. */
export const recommendedDesigns = [
  {id: 'fresh', name: 'Fresh and simple', description: 'Green, dish cards in two columns', hero_style: 'garden', guest_layout: 'classic'},
  {id: 'printed', name: 'Printed menu', description: 'Warm brown, serif type, dotted lines', hero_style: 'bistro', guest_layout: 'menu'},
  {id: 'photos', name: 'Photos first', description: 'Sunny, with a grid of dish photos', hero_style: 'peach', guest_layout: 'gallery'},
  {id: 'bold', name: 'Bold and dark', description: 'Dark grey, big capitals, price tags', hero_style: 'charcoal', guest_layout: 'bold'},
];

/** Whether a choice is one of the recommended designs. With the restaurant's own colour only the
 * layout counts, since the colour then replaces the style's. */
export const isRecommended = (style, layout, ownColor) =>
  recommendedDesigns.some(design => design.guest_layout === layout && (ownColor || design.hero_style === style));

