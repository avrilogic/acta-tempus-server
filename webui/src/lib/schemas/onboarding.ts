import * as v from 'valibot';
import { ActivityFormSchema } from './activity.js';
import { CustomerFormSchema } from './customer.js';
import { SaveProjectSchema } from './project.js';
import { WorktimeSettingsSchema } from './worktime.js';

export const AddActivitySchema = ActivityFormSchema;
export const SaveCustomerSchema = CustomerFormSchema;
export { SaveProjectSchema };
export const SaveWorktimeSchema = WorktimeSettingsSchema;

export type AddActivityInput = v.InferInput<typeof AddActivitySchema>;
export type SaveCustomerInput = v.InferInput<typeof SaveCustomerSchema>;
export type SaveProjectInput = v.InferInput<typeof SaveProjectSchema>;
export type SaveWorktimeInput = v.InferInput<typeof SaveWorktimeSchema>;
