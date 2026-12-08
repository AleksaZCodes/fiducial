/* Derived by fid build — do not edit. Unit @@UNIT@@. */
MEMORY {
    BOOT2 : ORIGIN = @@FLASH_BASE@@, LENGTH = 0x100
    FLASH : ORIGIN = @@FLASH_BASE@@ + 0x100, LENGTH = @@FLASH_LEN@@ - 0x100
    RAM   : ORIGIN = 0x20000000, LENGTH = @@RAM_KIB@@K
}
