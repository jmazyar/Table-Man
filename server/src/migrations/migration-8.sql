-- The layout of the guest page, chosen with its colour style: classic, menu, gallery, bold or minimal
ALTER TABLE owners ADD COLUMN guest_layout TEXT NOT NULL DEFAULT 'classic'
