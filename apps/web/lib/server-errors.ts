/* What the server refused, as a code rather than a sentence.
 *
 * A server action runs before anyone has told the server which language the
 * browser is set to — the choice lives in localStorage. Returning Czech text
 * would mean an English interface showing one Czech sentence whenever a save
 * failed, which is exactly the kind of half-translation that looks broken.
 *
 * So the server names the problem and the dictionaries say it out loud.
 */
export type ServerErrorCode =
  | 'noBackend'
  | 'notSignedIn'
  | 'forbidden'
  | 'notFound'
  | 'unexpected'
  | 'emptyName'
  | 'orgNameTooShort'
  | 'orgOwnerOnly'
  | 'orgAdminOnly'
  | 'invalidEmail'
  | 'cannotInviteOwner'
  | 'cannotRemoveOwner'
  | 'cannotChangeOwnRole'
  | 'invalidDomain'
  | 'publicDomain'
  | 'notYourDomain'
  | 'domainTaken'
  | 'tooManyBuildings'
  | 'footprintTooComplex'
  | 'tooManyDormers'
  | 'notAMember'
  | 'tokenNeedsLabel'
  | 'ownsOrganization';
