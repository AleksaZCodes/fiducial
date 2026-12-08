/* Derived by fid build — do not edit. Unit @@UNIT@@. */
MEMORY {
    FLASH : ORIGIN = @@FLASH_BASE@@, LENGTH = @@FLASH_LEN@@
    RAM   : ORIGIN = 0x20000000, LENGTH = @@RAM_KIB@@K
}
