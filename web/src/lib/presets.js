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

export const layoutFor = id => guestLayouts.find(layout => layout.id === id) || guestLayouts[0];
